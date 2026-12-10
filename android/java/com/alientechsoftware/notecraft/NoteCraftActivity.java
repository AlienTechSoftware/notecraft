package com.alientechsoftware.notecraft;

import android.Manifest;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.UriPermission;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.DocumentsContract;
import android.provider.Settings;
import android.util.Log;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.InputMethodManager;
import android.webkit.MimeTypeMap;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;

/**
 * NoteCraft's activity: Android's NativeActivity, which runs libnotecraft_android.so, plus what
 * only Java can reach. The Rust side (crates/ui-egui/src/java.android.rs) calls the static
 * methods here through JNI from the app's own thread; nothing here calls into Rust.
 *
 * <ul>
 *   <li>The system clipboard (issue #671).
 *   <li>A view the soft keyboard can talk to, so composing input works (issue #672): see
 *       {@link InputView}.
 *   <li>The same view hosts the screen reader's tree (issue #673): the vendored accesskit_winit
 *       asks for it through {@link #getAccessibilityHost()}.
 *   <li>Access to folders outside the app's own storage (issues #636, #657).
 *   <li>Folders another app shares through the system's folder picker (issue #862), which
 *       NoteCraft copies to the device and keeps in step (crates/store/src/mirror.rs).
 * </ul>
 */
public class NoteCraftActivity extends NativeActivity {
    /** The activity on screen, or null between onDestroy and the next onCreate. */
    static volatile NoteCraftActivity current;

    /** Pictures larger than this are not read from the clipboard. */
    private static final int MAX_PICTURE_BYTES = 64 * 1024 * 1024;

    private static final int STORAGE_REQUEST = 7301;

    private static final int SHARED_FOLDER_REQUEST = 8621;

    /** The folder the picker answered with, until it is taken: "" when cancelled, "!" when no picker opened. */
    private static String pickedFolder;

    InputView input;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        input = new InputView(this);
        // On the window itself, not in the content area under the status bar: the native window
        // draws from the window's top corner, so egui's coordinates are the window's, and the
        // screen reader places its tree by this view's position. In the content area every
        // focus box and touch landed a status bar's height too low.
        ViewGroup window = (ViewGroup) getWindow().getDecorView();
        window.addView(input, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        current = this;
    }

    @Override
    protected void onDestroy() {
        if (current == this) {
            current = null;
        }
        super.onDestroy();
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

    // ---- Folders other apps share (issue #862) ----
    //
    // A cloud app such as Google Drive can share a folder through the system's folder picker. The
    // picker answers with a tree address (content://...), and access to it is kept across restarts
    // with a persisted permission. NoteCraft lists, reads and writes the documents in that tree
    // here; the Rust side keeps a copy on the device in step with it. Paths never cross: Rust names
    // documents by the ids these methods answer with. Every method answers null or false on failure,
    // and the reason goes to the log.

    /** Opens the system's folder picker. The answer is taken with {@link #takePickedFolder()}. */
    public static boolean pickSharedFolder() {
        final NoteCraftActivity activity = current;
        if (activity == null) {
            return false;
        }
        activity.runOnUiThread(() -> {
            try {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
                activity.startActivityForResult(intent, SHARED_FOLDER_REQUEST);
            } catch (Exception e) {
                Log.w("NoteCraft", "no folder picker: " + e);
                setPickedFolder("!");
            }
        });
        return true;
    }

    private static synchronized void setPickedFolder(String answer) {
        pickedFolder = answer;
    }

    /** The picker's answer once, then null: a tree address, "" when cancelled, "!" when no picker opened. */
    public static synchronized String takePickedFolder() {
        String answer = pickedFolder;
        pickedFolder = null;
        return answer;
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode != SHARED_FOLDER_REQUEST) {
            super.onActivityResult(requestCode, resultCode, data);
            return;
        }
        Uri tree = resultCode == RESULT_OK && data != null ? data.getData() : null;
        if (tree == null) {
            setPickedFolder("");
            return;
        }
        try {
            getContentResolver().takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (Exception e) {
            // Usable until the app stops; the Rust side says so when access is gone later.
            Log.w("NoteCraft", "the shared folder's access could not be kept: " + e);
        }
        setPickedFolder(tree.toString());
    }

    private static ContentResolver resolver() {
        NoteCraftActivity activity = current;
        return activity == null ? null : activity.getContentResolver();
    }

    private static Uri document(Uri tree, String id) {
        String doc = id == null || id.isEmpty() ? DocumentsContract.getTreeDocumentId(tree) : id;
        return DocumentsContract.buildDocumentUriUsingTree(tree, doc);
    }

    /** "size:modified" of one document, as the listing gives it, or null. */
    private static String stampOf(ContentResolver resolver, Uri uri) {
        String[] columns = {DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED};
        try (Cursor c = resolver.query(uri, columns, null, null, null)) {
            if (c == null || !c.moveToFirst()) {
                return null;
            }
            return (c.isNull(0) ? 0 : c.getLong(0)) + ":" + (c.isNull(1) ? 0 : c.getLong(1));
        }
    }

    /** Whether NoteCraft still holds read and write access to the shared folder. */
    public static boolean canUseSharedFolder(String tree) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return false;
        }
        for (UriPermission permission : resolver.getPersistedUriPermissions()) {
            if (permission.getUri().toString().equals(tree) && permission.isReadPermission() && permission.isWritePermission()) {
                return true;
            }
        }
        return false;
    }

    /** Gives the shared folder's access back, when it is unlinked. Its files are not touched. */
    public static void forgetSharedFolder(String tree) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return;
        }
        try {
            resolver.releasePersistableUriPermission(Uri.parse(tree), Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (Exception e) {
            Log.w("NoteCraft", "forgetSharedFolder: " + e);
        }
    }

    /** The shared folder's name, as the app that shares it gives it. */
    public static String sharedFolderName(String tree) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return null;
        }
        String[] columns = {DocumentsContract.Document.COLUMN_DISPLAY_NAME};
        try (Cursor c = resolver.query(document(Uri.parse(tree), ""), columns, null, null, null)) {
            return c != null && c.moveToFirst() ? c.getString(0) : null;
        } catch (Exception e) {
            Log.w("NoteCraft", "sharedFolderName: " + e);
            return null;
        }
    }

    /**
     * The documents in one folder of the tree ("" for the tree itself), one per line:
     * id, name, 1 for a folder or 0, and "size:modified", separated by tabs.
     */
    public static String listSharedFolder(String tree, String id) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return null;
        }
        String[] columns = {
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED,
        };
        StringBuilder out = new StringBuilder();
        Uri children;
        try {
            Uri treeUri = Uri.parse(tree);
            String parent = id == null || id.isEmpty() ? DocumentsContract.getTreeDocumentId(treeUri) : id;
            children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parent);
        } catch (Exception e) {
            Log.w("NoteCraft", "listSharedFolder: " + e);
            return null;
        }
        try (Cursor c = resolver.query(children, columns, null, null, null)) {
            if (c == null) {
                return null;
            }
            // A provider still fetching the folder (Google Drive's does) answers with part of it
            // and says so; taken as it is, the missing part would look deleted. Not listed yet.
            Bundle extras = c.getExtras();
            if (extras != null && (extras.getBoolean(DocumentsContract.EXTRA_LOADING) || extras.getString(DocumentsContract.EXTRA_ERROR) != null)) {
                Log.w("NoteCraft", "listSharedFolder: the provider is still loading the folder or reported an error");
                return null;
            }
            while (c.moveToNext()) {
                String name = c.getString(1);
                if (name == null || name.contains("\t") || name.contains("\n")) {
                    Log.w("NoteCraft", "passed over a shared document with a name NoteCraft cannot hold");
                    continue;
                }
                boolean folder = DocumentsContract.Document.MIME_TYPE_DIR.equals(c.getString(2));
                long size = c.isNull(3) ? 0 : c.getLong(3);
                long modified = c.isNull(4) ? 0 : c.getLong(4);
                out.append(c.getString(0)).append('\t').append(name).append('\t').append(folder ? '1' : '0').append('\t');
                out.append(folder ? "" : size + ":" + modified).append('\n');
            }
            return out.toString();
        } catch (Exception e) {
            Log.w("NoteCraft", "listSharedFolder: " + e);
            return null;
        }
    }

    /** The bytes of one document, or null. */
    public static byte[] readSharedFile(String tree, String id) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return null;
        }
        try (InputStream in = resolver.openInputStream(document(Uri.parse(tree), id))) {
            if (in == null) {
                return null;
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buffer = new byte[64 * 1024];
            int read;
            while ((read = in.read(buffer)) > 0) {
                out.write(buffer, 0, read);
            }
            return out.toByteArray();
        } catch (Exception e) {
            Log.w("NoteCraft", "readSharedFile: " + e);
            return null;
        }
    }

    /** Replaces one document's bytes. Answers its new "size:modified", or null. */
    public static String writeSharedFile(String tree, String id, byte[] bytes) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return null;
        }
        try {
            Uri uri = document(Uri.parse(tree), id);
            OutputStream out;
            try {
                out = resolver.openOutputStream(uri, "wt");
            } catch (Exception e) {
                // Some providers know only "w", which replaces the whole document as well.
                out = resolver.openOutputStream(uri, "w");
            }
            if (out == null) {
                return null;
            }
            try (OutputStream stream = out) {
                stream.write(bytes);
            }
            String stamp = stampOf(resolver, uri);
            return stamp == null ? bytes.length + ":0" : stamp;
        } catch (Exception e) {
            Log.w("NoteCraft", "writeSharedFile: " + e);
            return null;
        }
    }

    /**
     * Makes a file or folder named name in the folder parent ("" for the tree itself). Answers its
     * id, or null. A provider that gives it another name (one already in use) has it taken away
     * again, so a file never lands under a name NoteCraft did not ask for.
     */
    public static String createSharedItem(String tree, String parent, String name, boolean folder) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return null;
        }
        Uri treeUri = Uri.parse(tree);
        String mime = DocumentsContract.Document.MIME_TYPE_DIR;
        if (!folder) {
            int dot = name.lastIndexOf('.');
            String guessed = dot > 0 ? MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1).toLowerCase()) : null;
            mime = guessed == null ? "application/octet-stream" : guessed;
        }
        try {
            Uri made = DocumentsContract.createDocument(resolver, document(treeUri, parent), mime, name);
            if (made == null) {
                return null;
            }
            String[] columns = {DocumentsContract.Document.COLUMN_DISPLAY_NAME};
            String given = null;
            try (Cursor c = resolver.query(made, columns, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    given = c.getString(0);
                }
            }
            if (given != null && !given.equals(name)) {
                Log.w("NoteCraft", "the shared folder renamed a new item; it was taken away again");
                DocumentsContract.deleteDocument(resolver, made);
                return null;
            }
            return DocumentsContract.getDocumentId(made);
        } catch (Exception e) {
            Log.w("NoteCraft", "createSharedItem: " + e);
            return null;
        }
    }

    /** Removes one document, or an empty folder. */
    public static boolean deleteSharedItem(String tree, String id) {
        ContentResolver resolver = resolver();
        if (resolver == null) {
            return false;
        }
        try {
            return DocumentsContract.deleteDocument(resolver, document(Uri.parse(tree), id));
        } catch (Exception e) {
            Log.w("NoteCraft", "deleteSharedItem: " + e);
            return false;
        }
    }
}
