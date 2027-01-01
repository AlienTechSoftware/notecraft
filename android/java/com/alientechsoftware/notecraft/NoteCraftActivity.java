package com.alientechsoftware.notecraft;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.system.ErrnoException;
import android.system.Os;
import android.util.Log;
import android.view.DragAndDropPermissions;
import android.view.DragEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;

/**
 * NoteCraft's activity: Android's NativeActivity, which runs libnotecraft_android.so, plus what
 * only Java can reach. The Rust side (crates/ui-egui/src/java.android.rs) calls the static
 * methods here through JNI from the app's own thread; nothing here calls into Rust.
 *
 * <ul>
 *   <li>The system clipboard (issue #671), and pictures dragged in from other apps.
 *   <li>A view the soft keyboard can talk to, so composing input works (issue #672): see
 *       {@link InputView}.
 *   <li>The same view hosts the screen reader's tree (issue #673): the vendored accesskit_winit
 *       asks for it through {@link #getAccessibilityHost()}.
 *   <li>Access to folders outside the app's own storage (issues #636, #657).
 *   <li>A temporary folder the native code can write, through TMPDIR (issue #988).
 * </ul>
 */
public class NoteCraftActivity extends NativeActivity {
    /** The activity on screen, or null between onDestroy and the next onCreate. */
    static volatile NoteCraftActivity current;

    /** Pictures larger than this are not read from the clipboard. */
    private static final int MAX_PICTURE_BYTES = 64 * 1024 * 1024;

    private static final int STORAGE_REQUEST = 7301;

    private static final String ARTCRAFT_PREFS = "artcraft_prefs";
    private static final String IMMERSIVE_FULLSCREEN_KEY = "immersive_fullscreen";
    private static final String KEYBOARD_REDRAW_KEY = "keyboard_redraw";

    InputView input;
    private SafBridge safBridge;
    private volatile boolean keyboardRedrawEnabled = true;
    private volatile int imeInsetBottom = 0;
    private boolean imeInsetsObserved = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // Rust's std::env::temp_dir() reads TMPDIR and otherwise gives /data/local/tmp, which
        // an app cannot write. Android 13 and later set TMPDIR to the cache folder for every
        // app; Android 8 to 12, and HarmonyOS built on them, do not, and printouts, Ink to
        // Text and .onepkg imports failed with "permission denied" (issue #988). Set it here,
        // as Android 13 does, before NativeActivity starts the native code.
        try {
            Os.setenv("TMPDIR", getCacheDir().getAbsolutePath(), true);
        } catch (ErrnoException e) {
            Log.w("NoteCraft", "cannot set TMPDIR: temporary files will fail", e);
        }
        keyboardRedrawEnabled = getSharedPreferences(ARTCRAFT_PREFS, MODE_PRIVATE).getBoolean(KEYBOARD_REDRAW_KEY, true);
        safBridge = new SafBridge(this);
        super.onCreate(savedInstanceState);
        input = new InputView(this);
        // On the window itself, not in the content area under the status bar: the native window
        // draws from the window's top corner, so egui's coordinates are the window's, and the
        // screen reader places its tree by this view's position. In the content area every
        // focus box and touch landed a status bar's height too low.
        ViewGroup window = (ViewGroup) getWindow().getDecorView();
        window.addView(input, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        // The view covers the window, so a picture dragged in from another app lands on it.
        input.setOnDragListener(this::onDrag);
        // Copies left by an earlier process go, once: an activity made again in this process can
        // still have copies queued, or being made, for the window to take.
        synchronized (DROP_LOCK) {
            if (!dropsCleared) {
                deleteTree(new File(getCacheDir(), DROPS));
                dropsCleared = true;
            }
        }
        current = this;
        installKeyboardRedraw();
        applyKeyboardRedrawSoftInput();
        applyImmersiveFullscreen();
        getWindow().getDecorView().post(this::applyImmersiveFullscreen);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        // InputConnection callbacks and this callback run on the UI thread. Retire the
        // connection before NativeActivity reports focus loss to the render thread.
        // Accepted records stay queued for the final frame, including the last commit.
        if (!hasFocus && input != null) {
            input.leaving();
        }
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            applyImmersiveFullscreen();
            View decor = getWindow() != null ? getWindow().getDecorView() : null;
            if (decor != null) {
                decor.requestApplyInsets();
            }
        }
    }

    @Override
    protected void onDestroy() {
        if (current == this) {
            current = null;
        }
        super.onDestroy();
    }

    // ---- Android display and touch settings (ArtCraft builder) ----

    /** Whether the ArtCraft fullscreen setting is on. */
    public boolean isImmersiveFullscreen() {
        return getSharedPreferences(ARTCRAFT_PREFS, MODE_PRIVATE).getBoolean(IMMERSIVE_FULLSCREEN_KEY, true);
    }

    /** Saves the fullscreen setting and applies it to the window at once. */
    public void setImmersiveFullscreen(final boolean enabled) {
        getSharedPreferences(ARTCRAFT_PREFS, MODE_PRIVATE).edit().putBoolean(IMMERSIVE_FULLSCREEN_KEY, enabled).apply();
        runOnUiThread(() -> {
            applyImmersiveFullscreen();
            View decor = getWindow() != null ? getWindow().getDecorView() : null;
            if (decor != null) {
                decor.requestApplyInsets();
                decor.requestLayout();
            }
            InputView.wake();
        });
    }

    @SuppressWarnings("deprecation")
    private void applyImmersiveFullscreen() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        boolean immersive = isImmersiveFullscreen();
        View decor = window.getDecorView();
        try {
            window.setStatusBarColor(0x00000000);
            window.setNavigationBarColor(0x00000000);
        } catch (RuntimeException e) {
            Log.w("NoteCraft", "cannot make the system bars transparent", e);
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.setDecorFitsSystemWindows(!immersive);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                if (immersive) {
                    controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                    controller.hide(WindowInsets.Type.systemBars());
                } else {
                    controller.show(WindowInsets.Type.systemBars());
                }
            }
            return;
        }
        int visibility = decor.getSystemUiVisibility();
        visibility |= View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN;
        if (immersive) {
            visibility |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        } else {
            visibility &= ~(View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
        decor.setSystemUiVisibility(visibility);
    }

    /** Whether the window makes room for the on-screen keyboard. */
    public boolean isKeyboardRedrawEnabled() {
        return keyboardRedrawEnabled;
    }

    /** Saves the keyboard-redraw setting and applies it to the current window. */
    public void setKeyboardRedrawEnabled(final boolean enabled) {
        keyboardRedrawEnabled = enabled;
        getSharedPreferences(ARTCRAFT_PREFS, MODE_PRIVATE).edit().putBoolean(KEYBOARD_REDRAW_KEY, enabled).apply();
        runOnUiThread(() -> {
            applyKeyboardRedrawSoftInput();
            View decor = getWindow() != null ? getWindow().getDecorView() : null;
            if (decor != null) {
                decor.requestApplyInsets();
                decor.requestLayout();
            }
            InputView.wake();
        });
    }

    /**
     * Stops Android resizing the window for the keyboard when keyboard redraw is off, so the
     * keyboard overlays the window; when on, the window follows the keyboard as it normally does.
     */
    @SuppressWarnings("deprecation")
    private void applyKeyboardRedrawSoftInput() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        int adjust = keyboardRedrawEnabled
                ? WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
                : WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING;
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_UNSPECIFIED | adjust);
    }

    /** The height of the on-screen keyboard in pixels, or zero when the setting is off. */
    public int imeInsetBottom() {
        return keyboardRedrawEnabled ? imeInsetBottom : 0;
    }

    private void installKeyboardRedraw() {
        if (imeInsetsObserved || getWindow() == null) {
            return;
        }
        View decor = getWindow().getDecorView();
        if (decor == null) {
            return;
        }
        imeInsetsObserved = true;
        decor.getViewTreeObserver().addOnGlobalLayoutListener(() -> updateImeInset(decor.getRootWindowInsets()));
        input.setOnApplyWindowInsetsListener((view, insets) -> {
            updateImeInset(insets);
            return insets;
        });
        decor.post(() -> updateImeInset(decor.getRootWindowInsets()));
    }

    private void updateImeInset(WindowInsets insets) {
        if (insets == null) {
            return;
        }
        int bottom = 0;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Insets ime = insets.getInsets(WindowInsets.Type.ime());
            bottom = Math.max(0, ime.bottom);
        }
        if (bottom != imeInsetBottom) {
            imeInsetBottom = bottom;
            if (keyboardRedrawEnabled) {
                InputView.wake();
            }
        }
    }

    /**
     * The view the screen reader explores, called by the vendored accesskit_winit; null when
     * there is none to offer. The screen reader's bridge registers native methods, and an x86
     * device running this arm64 library through ARM translation (an emulator, a Chromebook)
     * calls them as x86 code and crashes, so there the window runs without it.
     */
    public View getAccessibilityHost() {
        if (translated()) {
            Log.w("NoteCraft", "running under ARM translation: no screen reader bridge");
            return null;
        }
        return input;
    }

    private boolean translated() {
        String libraries = getApplicationInfo().nativeLibraryDir;
        String[] abis = Build.SUPPORTED_ABIS;
        return libraries != null && abis.length > 0 && abis[0].startsWith("x86") && (libraries.endsWith("/arm64") || libraries.endsWith("/arm"));
    }

    // ---- The clipboard ----

    private static ClipboardManager clipboard() {
        NoteCraftActivity activity = current;
        return activity == null ? null : (ClipboardManager) activity.getSystemService(Context.CLIPBOARD_SERVICE);
    }

    /** The clipboard's text, or null when it holds none. */
    public static String clipboardText() {
        ClipboardManager board = clipboard();
        NoteCraftActivity activity = current;
        if (board == null || activity == null || !board.hasPrimaryClip()) {
            return null;
        }
        ClipData clip = board.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        CharSequence text = clip.getItemAt(0).coerceToText(activity);
        return text == null || text.length() == 0 ? null : text.toString();
    }

    /** The clipboard's HTML, or null when the app that copied supplied none. */
    public static String clipboardHtml() {
        ClipboardManager board = clipboard();
        if (board == null || !board.hasPrimaryClip()) {
            return null;
        }
        ClipData clip = board.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        return clip.getItemAt(0).getHtmlText();
    }

    /** Puts text on the clipboard, and HTML beside it when html is not null. */
    public static boolean setClipboard(String text, String html) {
        ClipboardManager board = clipboard();
        if (board == null) {
            return false;
        }
        ClipData clip = html == null ? ClipData.newPlainText("NoteCraft", text) : ClipData.newHtmlText("NoteCraft", text, html);
        board.setPrimaryClip(clip);
        return true;
    }

    /**
     * Whether the clipboard holds a picture, from its description only. Reading the clip itself
     * makes Android 12 and later show a "pasted from your clipboard" notice, and this is asked
     * while a menu is drawn.
     */
    public static boolean clipboardHasPicture() {
        ClipboardManager board = clipboard();
        if (board == null || !board.hasPrimaryClip()) {
            return false;
        }
        ClipDescription description = board.getPrimaryClipDescription();
        return description != null && description.hasMimeType("image/*");
    }

    /** The encoded bytes (PNG, JPEG, WebP, ...) of the picture on the clipboard, or null. */
    public static byte[] clipboardPicture() {
        NoteCraftActivity activity = current;
        Uri uri = pictureUri();
        if (activity == null || uri == null) {
            return null;
        }
        try (InputStream in = activity.getContentResolver().openInputStream(uri)) {
            if (in == null) {
                return null;
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = in.read(buffer)) > 0) {
                out.write(buffer, 0, read);
                if (out.size() > MAX_PICTURE_BYTES) {
                    return null;
                }
            }
            return out.toByteArray();
        } catch (Exception e) {
            return null;
        }
    }

    private static Uri pictureUri() {
        ClipboardManager board = clipboard();
        if (board == null || !clipboardHasPicture()) {
            return null;
        }
        ClipData clip = board.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        return clip.getItemAt(0).getUri();
    }

    // ---- Dragging in from other apps ----

    /** The cache folder dropped pictures are copied into until the page takes them. */
    private static final String DROPS = "drops";
    /** The extensions the page shows as a picture (notecraft_store::assets::media_kind). */
    private static final String[] PICTURE_EXTENSIONS = {"png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "jxl"};

    private static final Object DROP_LOCK = new Object();
    /**
     * The drops whose copies are made, until Rust takes them, each as lines: the page it landed
     * on (empty for none), how many of its items were not pictures, the name of the first
     * unreadable picture (or empty), then one
     * copied picture a line.
     */
    private static final java.util.Map<Integer, String> DROPPED = new java.util.HashMap<>();
    /** Number of the next landing to deliver; workers may finish out of order. */
    private static int nextDrop = 1;
    /** The page a drop is for now, as the window last said; empty while no page has it. */
    private static String dropPage = "";
    /** How many drops have landed, which numbers each one's folder in the cache. */
    private static int drops;
    /** Whether this process has cleared the copies an earlier one left in the cache. */
    private static boolean dropsCleared;

    /**
     * A drag from another app: a screenshot's preview, a picture in a browser or a gallery. Every
     * drag is accepted, so dropping something NoteCraft cannot take in yet is said in the window.
     */
    private boolean onDrag(View view, DragEvent event) {
        if (event.getAction() != DragEvent.ACTION_DROP) {
            return true;
        }
        ClipData clip = event.getClipData();
        if (clip == null || clip.getItemCount() == 0) {
            return false;
        }
        // The right to read the dropped items ends when it is released, so each picture is copied
        // first, off the UI thread, and the window is woken to take the copies.
        DragAndDropPermissions permissions = requestDragAndDropPermissions(event);
        ContentResolver resolver = getContentResolver();
        // The drop is for the page on screen as it lands, not one opened while the copies are made.
        int drop;
        String page;
        synchronized (DROP_LOCK) {
            drop = ++drops;
            page = dropPage;
        }
        File folder = new File(new File(getCacheDir(), DROPS), Integer.toString(drop));
        new Thread(() -> {
            try {
                copyDrop(resolver, clip, folder, page, drop);
            } catch (RuntimeException e) {
                // A provider failure must not leave a gap in the landing order.
                synchronized (DROP_LOCK) {
                    DROPPED.put(drop, page + "\n0\npicture\n");
                }
                deleteTree(folder);
            } finally {
                if (permissions != null) {
                    permissions.release();
                }
                InputView.wake();
            }
        }, "drop").start();
        return true;
    }

    private static void copyDrop(ContentResolver resolver, ClipData clip, File folder, String page, int drop) {
        StringBuilder taken = new StringBuilder();
        int others = 0;
        String failed = "";
        for (int i = 0; i < clip.getItemCount(); i++) {
            Uri uri = clip.getItemAt(i).getUri();
            String name = uri == null || !"content".equals(uri.getScheme()) ? null : pictureName(resolver, uri, clip.getDescription());
            // Each in a folder of its own, so two pictures of one name stay two.
            File copy = name == null ? null : copyAtMost(resolver, uri, new File(new File(folder, Integer.toString(i)), name));
            if (name == null) {
                others++;
            } else if (copy == null) {
                if (failed.isEmpty()) {
                    failed = name;
                }
            } else {
                taken.append(copy.getAbsolutePath()).append('\n');
            }
        }
        synchronized (DROP_LOCK) {
            DROPPED.put(drop, page + "\n" + others + "\n" + failed + "\n" + taken);
        }
    }

    /**
     * The file name a dropped item is kept under, ending in an extension the page shows as a
     * picture; null when the item is not such a picture.
     */
    private static String pictureName(ContentResolver resolver, Uri uri, ClipDescription description) {
        String name = null;
        try (Cursor cursor = resolver.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                name = cursor.getString(0);
            }
        } catch (Exception e) {
            Log.w("NoteCraft", "drop: could not read picture name");
        }
        if (name == null || name.isEmpty()) {
            name = uri.getLastPathSegment();
        }
        name = name == null || name.isEmpty() ? "picture" : name.replaceAll("[\\\\/:*?\"<>|\\r\\n]", "_");
        int dot = name.lastIndexOf('.');
        String extension = dot < 0 ? "" : name.substring(dot + 1).toLowerCase(java.util.Locale.ROOT);
        for (String known : PICTURE_EXTENSIONS) {
            if (known.equals(extension)) {
                return name;
            }
        }
        String type;
        try {
            type = resolver.getType(uri);
        } catch (RuntimeException e) {
            type = null;
        }
        if (type == null && description != null && description.getMimeTypeCount() == 1) {
            type = description.getMimeType(0);
        }
        String byType = extensionOf(type);
        return byType == null ? null : name + "." + byType;
    }

    private static String extensionOf(String type) {
        if (type == null || !type.startsWith("image/")) {
            return null;
        }
        String subtype = type.substring("image/".length()).toLowerCase(java.util.Locale.ROOT);
        if (subtype.equals("svg+xml")) {
            return "svg";
        }
        for (String known : PICTURE_EXTENSIONS) {
            if (known.equals(subtype)) {
                return known;
            }
        }
        return null;
    }

    /** Copies uri to file, no larger than the clipboard takes; null when it cannot. */
    private static File copyAtMost(ContentResolver resolver, Uri uri, File file) {
        File parent = file.getParentFile();
        if (parent == null || (!parent.isDirectory() && !parent.mkdirs())) {
            return null;
        }
        try (InputStream in = resolver.openInputStream(uri)) {
            if (in == null) {
                return null;
            }
            try (OutputStream out = new FileOutputStream(file)) {
                byte[] buffer = new byte[64 * 1024];
                long total = 0;
                int read;
                while ((read = in.read(buffer)) > 0) {
                    total += read;
                    if (total > MAX_PICTURE_BYTES) {
                        throw new java.io.IOException("larger than " + MAX_PICTURE_BYTES + " bytes");
                    }
                    out.write(buffer, 0, read);
                }
            }
            return file;
        } catch (Exception e) {
            Log.w("NoteCraft", "drop: could not copy picture");
            file.delete();
            return null;
        }
    }

    private static void deleteTree(File file) {
        File[] children = file.listFiles();
        if (children != null) {
            for (File child : children) {
                deleteTree(child);
            }
        }
        file.delete();
    }

    /** The window says which page a drop is for from now on; empty while no page has it. */
    public static void setDropPage(String page) {
        synchronized (DROP_LOCK) {
            dropPage = page == null ? "" : page;
        }
    }

    /** The oldest drop whose copies are made, in the lines {@link #DROPPED} holds; "" for none. */
    public static String takeDrop() {
        synchronized (DROP_LOCK) {
            String taken = DROPPED.remove(nextDrop);
            if (taken != null) {
                nextDrop++;
            }
            return taken == null ? "" : taken;
        }
    }

    // ---- The soft keyboard ----

    /** Shows or hides the soft keyboard for the block or text box with the caret. */
    public static void setKeyboard(final boolean shown) {
        final NoteCraftActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> activity.input.setKeyboard(shown));
    }

    /** Drops what the keyboard was composing: the caret moved somewhere else. */
    public static void resetKeyboard() {
        final NoteCraftActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> activity.input.reset());
    }

    /** What the keyboard sent since the last call, encoded as InputView.take() describes. */
    public static String takeKeyboardInput() {
        NoteCraftActivity activity = current;
        return activity == null ? null : activity.input.take();
    }

    /** Blocks for up to timeoutMs until the keyboard has sent something. Returns whether it has. */
    public static boolean waitForKeyboardInput(long timeoutMs) {
        return InputView.waitForInput(timeoutMs);
    }

    // ---- Folders outside the app's own storage ----

    /** Whether NoteCraft may read and write folders anywhere in shared storage. */
    public static boolean hasAllFilesAccess() {
        NoteCraftActivity activity = current;
        if (activity == null) {
            return false;
        }
        if (Build.VERSION.SDK_INT >= 30) {
            return Environment.isExternalStorageManager();
        }
        return activity.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED;
    }

    /**
     * Asks for access to shared storage. Android 11 and later grant it only on the system's
     * "All files access" screen, which this opens; Android 8 to 10 ask in a dialog.
     */
    public static void askAllFilesAccess() {
        final NoteCraftActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            try {
                if (Build.VERSION.SDK_INT >= 30) {
                    Intent intent = new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + activity.getPackageName()));
                    try {
                        activity.startActivity(intent);
                    } catch (Exception e) {
                        activity.startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                    }
                } else {
                    activity.requestPermissions(
                            new String[] {Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.WRITE_EXTERNAL_STORAGE}, STORAGE_REQUEST);
                }
            } catch (Exception e) {
                // The window says access is still missing; nothing else to do here.
            }
        });
    }

    /**
     * The roots of shared storage, one per line: the phone's own storage first, then any SD card
     * or USB drive Android has mounted.
     */
    @SuppressWarnings("deprecation")
    public static String storageRoots() {
        NoteCraftActivity activity = current;
        ArrayList<String> roots = new ArrayList<>();
        File primary = Environment.getExternalStorageDirectory();
        if (primary != null) {
            roots.add(primary.getAbsolutePath());
        }
        if (activity != null) {
            for (File dir : activity.getExternalFilesDirs(null)) {
                if (dir == null) {
                    continue;
                }
                // .../<volume>/Android/data/<package>/files: the volume is four levels up.
                File volume = dir.getParentFile();
                for (int i = 0; i < 3 && volume != null; i++) {
                    volume = volume.getParentFile();
                }
                if (volume != null && !roots.contains(volume.getAbsolutePath())) {
                    roots.add(volume.getAbsolutePath());
                }
            }
        }
        return String.join("\n", roots);
    }

    // ---- ArtCraft Android builder SAF bridge ----

    /** Answer the Rust shell's SAF picker immediately once its Activity result arrives. */
    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (safBridge != null) {
            safBridge.onActivityResult(requestCode, resultCode, data);
        }
    }

    /** Answer a folder picker waiting for the storage permission dialog (Android 8 to 10). */
    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (safBridge != null) {
            safBridge.onRequestPermissionsResult(requestCode, grantResults);
        }
    }

    /** Opens Android's all-files access screen when the Rust shell asks for broad storage access. */
    public void safRequestStoragePermission() {
        askAllFilesAccess();
    }

    /** Pending SAF picker results, consumed by the Rust bridge one at a time. */
    public String safPoll() {
        return safBridge == null ? null : safBridge.poll();
    }

    /** Starts the system open-document picker for a Rust `rfd` open request. */
    public void safRequestOpen(long id, boolean multiple) {
        if (safBridge != null) {
            safBridge.requestOpen(id, multiple);
        }
    }

    /** Starts the system create-document picker for a Rust `rfd` save request. */
    public void safRequestSave(long id, String suggestedName) {
        if (safBridge != null) {
            safBridge.requestSave(id, suggestedName);
        }
    }

    /** Starts the system open-document-tree picker for a Rust `rfd` folder request. */
    public void safRequestFolder(long id) {
        if (safBridge != null) {
            safBridge.requestFolder(id);
        }
    }

    /** Pushes a staged file back into the content:// URI the Save picker returned. */
    public String safCommit(String path) {
        return safBridge == null ? "ERROR: Android SAF bridge is not ready" : safBridge.commit(path);
    }

    /** The app's private staging root for picked and saved SAF documents. */
    public String safFilesDir() {
        return safBridge == null ? getFilesDir().getAbsolutePath() : safBridge.filesDir();
    }
}
