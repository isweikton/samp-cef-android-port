package com.sampcef;

import android.view.KeyEvent;

import org.json.JSONException;
import org.json.JSONObject;

final class KeyMap {
    private KeyMap() {
    }

    static final class Key {
        final String key;
        final String code;
        final int keyCode;
        final int location;

        Key(String key, String code, int keyCode, int location) {
            this.key = key;
            this.code = code;
            this.keyCode = keyCode;
            this.location = location;
        }
    }

    static Key map(KeyEvent event) {
        int code = event.getKeyCode();

        if (code >= KeyEvent.KEYCODE_A && code <= KeyEvent.KEYCODE_Z) {
            char letter = (char) ('A' + (code - KeyEvent.KEYCODE_A));
            return new Key(printable(event, String.valueOf(Character.toLowerCase(letter))), "Key" + letter, letter, 0);
        }

        if (code >= KeyEvent.KEYCODE_0 && code <= KeyEvent.KEYCODE_9) {
            int digit = code - KeyEvent.KEYCODE_0;
            return new Key(printable(event, String.valueOf(digit)), "Digit" + digit, '0' + digit, 0);
        }

        if (code >= KeyEvent.KEYCODE_NUMPAD_0 && code <= KeyEvent.KEYCODE_NUMPAD_9) {
            int digit = code - KeyEvent.KEYCODE_NUMPAD_0;
            return new Key(String.valueOf(digit), "Numpad" + digit, 96 + digit, 3);
        }

        if (code >= KeyEvent.KEYCODE_F1 && code <= KeyEvent.KEYCODE_F12) {
            int index = code - KeyEvent.KEYCODE_F1 + 1;
            return new Key("F" + index, "F" + index, 111 + index, 0);
        }

        switch (code) {
            case KeyEvent.KEYCODE_BACK:
            case KeyEvent.KEYCODE_ESCAPE:
                return new Key("Escape", "Escape", 27, 0);
            case KeyEvent.KEYCODE_ENTER:
                return new Key("Enter", "Enter", 13, 0);
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
                return new Key("Enter", "NumpadEnter", 13, 3);
            case KeyEvent.KEYCODE_SPACE:
                return new Key(" ", "Space", 32, 0);
            case KeyEvent.KEYCODE_TAB:
                return new Key("Tab", "Tab", 9, 0);
            case KeyEvent.KEYCODE_DEL:
                return new Key("Backspace", "Backspace", 8, 0);
            case KeyEvent.KEYCODE_FORWARD_DEL:
                return new Key("Delete", "Delete", 46, 0);
            case KeyEvent.KEYCODE_INSERT:
                return new Key("Insert", "Insert", 45, 0);
            case KeyEvent.KEYCODE_MOVE_HOME:
                return new Key("Home", "Home", 36, 0);
            case KeyEvent.KEYCODE_MOVE_END:
                return new Key("End", "End", 35, 0);
            case KeyEvent.KEYCODE_PAGE_UP:
                return new Key("PageUp", "PageUp", 33, 0);
            case KeyEvent.KEYCODE_PAGE_DOWN:
                return new Key("PageDown", "PageDown", 34, 0);
            case KeyEvent.KEYCODE_DPAD_LEFT:
                return new Key("ArrowLeft", "ArrowLeft", 37, 0);
            case KeyEvent.KEYCODE_DPAD_UP:
                return new Key("ArrowUp", "ArrowUp", 38, 0);
            case KeyEvent.KEYCODE_DPAD_RIGHT:
                return new Key("ArrowRight", "ArrowRight", 39, 0);
            case KeyEvent.KEYCODE_DPAD_DOWN:
                return new Key("ArrowDown", "ArrowDown", 40, 0);
            case KeyEvent.KEYCODE_DPAD_CENTER:
                return new Key("Enter", "Enter", 13, 0);
            case KeyEvent.KEYCODE_SHIFT_LEFT:
                return new Key("Shift", "ShiftLeft", 16, 1);
            case KeyEvent.KEYCODE_SHIFT_RIGHT:
                return new Key("Shift", "ShiftRight", 16, 2);
            case KeyEvent.KEYCODE_CTRL_LEFT:
                return new Key("Control", "ControlLeft", 17, 1);
            case KeyEvent.KEYCODE_CTRL_RIGHT:
                return new Key("Control", "ControlRight", 17, 2);
            case KeyEvent.KEYCODE_ALT_LEFT:
                return new Key("Alt", "AltLeft", 18, 1);
            case KeyEvent.KEYCODE_ALT_RIGHT:
                return new Key("Alt", "AltRight", 18, 2);
            case KeyEvent.KEYCODE_META_LEFT:
                return new Key("Meta", "MetaLeft", 91, 1);
            case KeyEvent.KEYCODE_META_RIGHT:
                return new Key("Meta", "MetaRight", 92, 2);
            case KeyEvent.KEYCODE_CAPS_LOCK:
                return new Key("CapsLock", "CapsLock", 20, 0);
            case KeyEvent.KEYCODE_NUM_LOCK:
                return new Key("NumLock", "NumLock", 144, 0);
            case KeyEvent.KEYCODE_SCROLL_LOCK:
                return new Key("ScrollLock", "ScrollLock", 145, 0);
            case KeyEvent.KEYCODE_BREAK:
                return new Key("Pause", "Pause", 19, 0);
            case KeyEvent.KEYCODE_SYSRQ:
                return new Key("PrintScreen", "PrintScreen", 44, 0);
            case KeyEvent.KEYCODE_MINUS:
                return new Key(printable(event, "-"), "Minus", 189, 0);
            case KeyEvent.KEYCODE_EQUALS:
                return new Key(printable(event, "="), "Equal", 187, 0);
            case KeyEvent.KEYCODE_LEFT_BRACKET:
                return new Key(printable(event, "["), "BracketLeft", 219, 0);
            case KeyEvent.KEYCODE_RIGHT_BRACKET:
                return new Key(printable(event, "]"), "BracketRight", 221, 0);
            case KeyEvent.KEYCODE_BACKSLASH:
                return new Key(printable(event, "\\"), "Backslash", 220, 0);
            case KeyEvent.KEYCODE_SEMICOLON:
                return new Key(printable(event, ";"), "Semicolon", 186, 0);
            case KeyEvent.KEYCODE_APOSTROPHE:
                return new Key(printable(event, "'"), "Quote", 222, 0);
            case KeyEvent.KEYCODE_GRAVE:
                return new Key(printable(event, "`"), "Backquote", 192, 0);
            case KeyEvent.KEYCODE_COMMA:
                return new Key(printable(event, ","), "Comma", 188, 0);
            case KeyEvent.KEYCODE_PERIOD:
                return new Key(printable(event, "."), "Period", 190, 0);
            case KeyEvent.KEYCODE_SLASH:
                return new Key(printable(event, "/"), "Slash", 191, 0);
            case KeyEvent.KEYCODE_NUMPAD_ADD:
                return new Key("+", "NumpadAdd", 107, 3);
            case KeyEvent.KEYCODE_NUMPAD_SUBTRACT:
                return new Key("-", "NumpadSubtract", 109, 3);
            case KeyEvent.KEYCODE_NUMPAD_MULTIPLY:
                return new Key("*", "NumpadMultiply", 106, 3);
            case KeyEvent.KEYCODE_NUMPAD_DIVIDE:
                return new Key("/", "NumpadDivide", 111, 3);
            case KeyEvent.KEYCODE_NUMPAD_DOT:
                return new Key(".", "NumpadDecimal", 110, 3);
            default:
                break;
        }

        int unicode = event.getUnicodeChar();

        if (unicode > 0) {
            return new Key(new String(Character.toChars(unicode)), "", Character.toUpperCase(unicode), 0);
        }

        return null;
    }

    private static String printable(KeyEvent event, String fallback) {
        int unicode = event.getUnicodeChar();
        return unicode > 0 ? new String(Character.toChars(unicode)) : fallback;
    }

    static String payload(KeyEvent event, Key key, String type) {
        try {
            JSONObject object = new JSONObject();
            object.put("type", type);
            object.put("key", key.key);
            object.put("code", key.code);
            object.put("keyCode", key.keyCode);
            object.put("charCode", key.key.codePointCount(0, key.key.length()) == 1 ? key.key.codePointAt(0) : 0);
            object.put("location", key.location);
            object.put("repeat", event.getRepeatCount() > 0);
            object.put("shift", event.isShiftPressed());
            object.put("ctrl", event.isCtrlPressed());
            object.put("alt", event.isAltPressed());
            object.put("meta", event.isMetaPressed());
            return object.toString();
        } catch (JSONException exception) {
            return null;
        }
    }

    static boolean isPrintable(Key key) {
        return key.key.codePointCount(0, key.key.length()) == 1;
    }
}
