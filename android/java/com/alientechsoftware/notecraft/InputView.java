package com.alientechsoftware.notecraft;

import android.content.Context;
import android.os.Build;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.text.BreakIterator;

/**
 * The view the soft keyboard talks to (issue #672), and the screen reader's host (issue #673).
 *
 * <p>NativeActivity's own view gives the keyboard a connection that turns text into key presses,
 * so composing (Chinese, Japanese and Korean input, swipe typing, autocorrect) never reached
 * NoteCraft. This view gives it a real editor connection instead and queues what it sends:
 *
 * <ul>
 *   <li>{@code p<text>}: the text being composed now (egui's IME preedit).
 *   <li>{@code c<text>}: text committed at the caret.
 *   <li>{@code k<keycode>,<1 down|0 up>,<meta state>}: a key the keyboard pressed (Enter,
 *       Backspace, arrows).
 * </ul>
 *
 * Records are separated by U+001E. The Rust side takes the queue each frame
 * ({@link NoteCraftActivity#takeKeyboardInput}) and a waiting thread of its own wakes the window
 * when something arrives ({@link NoteCraftActivity#waitForKeyboardInput}).
 *
 * <p>The editor the keyboard sees holds only the last words committed since the caret last
 * moved, so autocorrect and swipe spacing have context. When the caret moves by a tap, NoteCraft
 * calls {@link #reset()}, and anything still arriving from the old connection is dropped.
 */
final class InputView extends View {
    private static final char SEPARATOR = '\u001e';
    /** How much committed text the keyboard is shown, at most. */
    private static final int CONTEXT_CHARS = 120;

    private static final Object LOCK = new Object();
    private static final StringBuilder PENDING = new StringBuilder();
    private static boolean signalled;

    /** How many times a show the keyboard ignored is asked again, and how far apart. */
    private static final int SHOW_TRIES = 5;
    private static final long SHOW_RETRY_MS = 80;

    private boolean wanted;
    private int generation;
    /** The connection the keyboard holds now, so its last composing text can be committed. */
    private Connection connection;
    private int showTries;
    /** Shows the keyboard again when a show came before the keyboard was ready for it. */
    private final Runnable showAgain = this::showKeyboard;

    InputView(Context context) {
        super(context);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return wanted;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo out) {
        // No TYPE_TEXT_FLAG_CAP_SENTENCES: this view holds only what was typed since the caret
        // last moved, so the keyboard cannot see where a sentence starts. Gboard took the empty
        // view for the start of one and capitalized the first word typed after every tap. Shift
        // still gives a capital.
        out.inputType = InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                | InputType.TYPE_TEXT_FLAG_AUTO_CORRECT;
        out.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_NONE;
        out.initialSelStart = 0;
        out.initialSelEnd = 0;
        generation++;
        connection = new Connection(this, generation);
        return connection;
    }

    private InputMethodManager keyboard() {
        return (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    void setKeyboard(boolean shown) {
        InputMethodManager keyboard = keyboard();
        if (shown) {
            // A Show posted by the previous frame can arrive after focus loss.
            if (keyboard == null || !hasWindowFocus()) {
                return;
            }
            if (!wanted || !hasFocus()) {
                wanted = true;
                requestFocus();
                keyboard.restartInput(this);
            }
            showTries = SHOW_TRIES;
            showKeyboard();
        } else if (wanted) {
            wanted = false;
            generation++;
            removeCallbacks(showAgain);
            if (keyboard != null) {
                keyboard.hideSoftInputFromWindow(getWindowToken(), 0);
                keyboard.restartInput(this);
            }
        }
    }

    /**
     * Asks for the keyboard (issue #727). On Android 11 and later the window's insets controller
     * asks too: Samsung Keyboard did not come up for showSoftInput alone. A show that comes while
     * the keyboard is still binding to a restarted connection is refused, so a refused one is
     * asked again a moment later, a few times.
     */
    private void showKeyboard() {
        removeCallbacks(showAgain);
        InputMethodManager keyboard = keyboard();
        if (keyboard == null || !wanted) {
            return;
        }
        if (!hasFocus()) {
            requestFocus();
        }
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController insets = getWindowInsetsController();
            if (insets != null) {
                insets.show(WindowInsets.Type.ime());
            }
        }
        if (!keyboard.showSoftInput(this, 0) && showTries-- > 0) {
            postDelayed(showAgain, SHOW_RETRY_MS);
        }
    }

    /**
     * The window is losing focus (the app is leaving the screen). Commits what the keyboard is
     * still composing, while the connection is live, then hides the keyboard. Only this path
     * keeps composing text: an ordinary hide, such as a tap outside the field, still drops it, so
     * it cannot reach a later editor.
     */
    void leaving() {
        if (wanted && connection != null) {
            connection.finishComposingText();
        }
        setKeyboard(false);
    }

    /** The caret moved: start the keyboard afresh, and show it again if it was put away. */
    void reset() {
        InputMethodManager keyboard = keyboard();
        generation++;
        if (keyboard != null && wanted) {
            requestFocus();
            keyboard.restartInput(this);
            showTries = SHOW_TRIES;
            showKeyboard();
        }
    }

    boolean isLive(int connection) {
        return wanted && connection == generation;
    }

    static void send(char kind, String payload) {
        synchronized (LOCK) {
            if (PENDING.length() > 0) {
                PENDING.append(SEPARATOR);
            }
            PENDING.append(kind).append(payload.replace(SEPARATOR, ' '));
            signalled = true;
            LOCK.notifyAll();
        }
    }

    /** Wakes the window for something other than the keyboard, such as a drop. */
    static void wake() {
        synchronized (LOCK) {
            signalled = true;
            LOCK.notifyAll();
        }
    }

    String take() {
        synchronized (LOCK) {
            if (PENDING.length() == 0) {
                return null;
            }
            String taken = PENDING.toString();
            PENDING.setLength(0);
            return taken;
        }
    }

    static boolean waitForInput(long timeoutMs) {
        synchronized (LOCK) {
            if (!signalled) {
                try {
                    LOCK.wait(timeoutMs);
                } catch (InterruptedException e) {
                    return false;
                }
            }
            boolean was = signalled;
            signalled = false;
            return was;
        }
    }

    /** One connection between the keyboard and this view, until the caret moves. */
    private static final class Connection extends BaseInputConnection {
        private final InputView view;
        private final int generation;

        Connection(InputView view, int generation) {
            super(view, true);
            this.view = view;
            this.generation = generation;
        }

        private boolean live() {
            return view.isLive(generation);
        }

        private String composing() {
            Editable text = getEditable();
            if (text == null) {
                return "";
            }
            int start = getComposingSpanStart(text);
            int end = getComposingSpanEnd(text);
            if (start < 0 || end < 0 || start == end) {
                return "";
            }
            return text.subSequence(Math.min(start, end), Math.max(start, end)).toString();
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            if (!live()) {
                return false;
            }
            super.setComposingText(text, newCursorPosition);
            send('p', text.toString());
            return true;
        }

        /**
         * The keyboard reopens a word it already committed, to correct it (Gboard does when
         * Backspace reaches a word). That word is already on the page: it is taken back off and
         * shown as composing text again.
         */
        @Override
        public boolean setComposingRegion(int start, int end) {
            if (!live()) {
                return false;
            }
            Editable text = getEditable();
            int caret = text == null ? -1 : Selection.getSelectionEnd(text);
            String before = composing();
            boolean ok = super.setComposingRegion(start, end);
            String after = composing();
            if (ok && before.isEmpty() && !after.isEmpty() && Math.max(start, end) == caret) {
                // One Backspace takes one character as the reader sees it (a grapheme cluster)
                // off the page, so a letter with a combining mark is one, not two.
                for (int i = 0; i < graphemes(after, 0, after.length()); i++) {
                    key(KeyEvent.KEYCODE_DEL);
                }
                send('p', after);
            }
            return ok;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            if (!live()) {
                return false;
            }
            super.commitText(text, newCursorPosition);
            commit(text.toString());
            trim();
            return true;
        }

        @Override
        public boolean finishComposingText() {
            if (!live()) {
                return false;
            }
            String text = composing();
            super.finishComposingText();
            if (!text.isEmpty()) {
                commit(text);
                trim();
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int beforeLength, int afterLength) {
            if (!live()) {
                return false;
            }
            // Counted in UTF-16 units, and the page deletes a grapheme cluster per key: an emoji
            // is two units but one Backspace, and so is a letter with a combining mark.
            Editable text = getEditable();
            int before = beforeLength;
            int after = afterLength;
            if (text != null) {
                int caret = Math.max(0, Selection.getSelectionStart(text));
                int known = Math.min(beforeLength, caret);
                before = graphemes(text, caret - known, caret) + (beforeLength - known);
                int end = Math.max(0, Selection.getSelectionEnd(text));
                int knownAfter = Math.min(afterLength, text.length() - end);
                after = graphemes(text, end, end + knownAfter) + (afterLength - knownAfter);
            }
            super.deleteSurroundingText(beforeLength, afterLength);
            for (int i = 0; i < before; i++) {
                key(KeyEvent.KEYCODE_DEL);
            }
            for (int i = 0; i < after; i++) {
                key(KeyEvent.KEYCODE_FORWARD_DEL);
            }
            return true;
        }

        /**
         * The same deletion counted in code points (API 24). The inherited method edits only this
         * editor and does not call deleteSurroundingText, so the page would keep the text.
         */
        @Override
        public boolean deleteSurroundingTextInCodePoints(int beforeLength, int afterLength) {
            if (!live()) {
                return false;
            }
            Editable text = getEditable();
            if (text == null) {
                return deleteSurroundingText(beforeLength, afterLength);
            }
            int caret = Math.max(0, Selection.getSelectionStart(text));
            int end = Math.max(caret, Selection.getSelectionEnd(text));
            int from = caret;
            for (int i = 0; i < beforeLength && from > 0; i++) {
                from = Character.offsetByCodePoints(text, from, -1);
            }
            int to = end;
            for (int i = 0; i < afterLength && to < text.length(); i++) {
                to = Character.offsetByCodePoints(text, to, 1);
            }
            // Code points beyond what this editor holds are on the page: one key each.
            int unknownBefore = beforeLength - Character.codePointCount(text, from, caret);
            int unknownAfter = afterLength - Character.codePointCount(text, end, to);
            deleteSurroundingText(caret - from, to - end);
            for (int i = 0; i < unknownBefore; i++) {
                key(KeyEvent.KEYCODE_DEL);
            }
            for (int i = 0; i < unknownAfter; i++) {
                key(KeyEvent.KEYCODE_FORWARD_DEL);
            }
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (!live()) {
                return false;
            }
            int code = event.getKeyCode();
            boolean down = event.getAction() == KeyEvent.ACTION_DOWN;
            int unicode = event.getUnicodeChar(event.getMetaState());
            if (!isEditingKey(code) && unicode != 0 && !event.isCtrlPressed() && !event.isAltPressed()) {
                // A keyboard that types digits or letters as key presses: they are text.
                if (down) {
                    String typed = new String(Character.toChars(unicode));
                    super.commitText(typed, 1);
                    commit(typed);
                    trim();
                }
                return true;
            }
            if (down) {
                mirror(code);
            }
            send('k', code + "," + (down ? 1 : 0) + "," + event.getMetaState());
            return true;
        }

        private static boolean isEditingKey(int code) {
            switch (code) {
                case KeyEvent.KEYCODE_ENTER:
                case KeyEvent.KEYCODE_NUMPAD_ENTER:
                case KeyEvent.KEYCODE_DEL:
                case KeyEvent.KEYCODE_FORWARD_DEL:
                case KeyEvent.KEYCODE_TAB:
                case KeyEvent.KEYCODE_ESCAPE:
                    return true;
                default:
                    return false;
            }
        }

        /**
         * Keeps this editor in step with a key sent to the page, so a word the keyboard reopens
         * later is the one the page has. Backspace and Delete take a grapheme cluster here too.
         * Any other key (Enter, Tab, an arrow) moves the caret somewhere this editor cannot
         * follow, so what it held is dropped and the keyboard starts again from nothing.
         */
        private void mirror(int code) {
            Editable text = getEditable();
            if (text == null) {
                return;
            }
            int start = Math.max(0, Selection.getSelectionStart(text));
            int end = Math.max(start, Selection.getSelectionEnd(text));
            if (code == KeyEvent.KEYCODE_DEL || code == KeyEvent.KEYCODE_FORWARD_DEL) {
                if (start == end) {
                    BreakIterator clusters = BreakIterator.getCharacterInstance();
                    clusters.setText(text.toString());
                    if (code == KeyEvent.KEYCODE_DEL && start > 0) {
                        start = clusters.preceding(start);
                    } else if (code == KeyEvent.KEYCODE_FORWARD_DEL && end < text.length()) {
                        end = clusters.following(end);
                    }
                }
                if (start != end) {
                    removeComposingSpans(text);
                    text.delete(start, end);
                }
                return;
            }
            removeComposingSpans(text);
            text.clear();
            Selection.setSelection(text, 0);
        }

        /** Committed text, with each line break as an Enter key, as the page expects it. */
        private void commit(String text) {
            int start = 0;
            for (int i = 0; i < text.length(); i++) {
                if (text.charAt(i) == '\n') {
                    if (i > start) {
                        send('c', text.substring(start, i));
                    }
                    key(KeyEvent.KEYCODE_ENTER);
                    start = i + 1;
                }
            }
            if (start < text.length() || text.isEmpty()) {
                send('c', text.substring(start));
            }
        }

        /** Grapheme clusters in text between from and to. */
        private static int graphemes(CharSequence text, int from, int to) {
            if (to <= from) {
                return 0;
            }
            BreakIterator clusters = BreakIterator.getCharacterInstance();
            clusters.setText(text.subSequence(from, to).toString());
            int count = 0;
            while (clusters.next() != BreakIterator.DONE) {
                count++;
            }
            return count;
        }

        private static void key(int code) {
            send('k', code + ",1,0");
            send('k', code + ",0,0");
        }

        /** Keeps only the last words in the keyboard's editor; the page holds the rest. */
        private void trim() {
            Editable text = getEditable();
            if (text == null || text.length() <= CONTEXT_CHARS * 2 || !composing().isEmpty()) {
                return;
            }
            text.delete(0, text.length() - CONTEXT_CHARS);
        }
    }
}
