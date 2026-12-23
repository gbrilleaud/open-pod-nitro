// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's keys: GLFW's numbers of a key's place on the keyboard (US names), whatever the
//! layout prints on it, as winit's `KeyCode`.

use winit::keyboard::KeyCode;

macro_rules! keys {
    ($($key:ident = $number:literal, $code:ident;)+) => {
        #[repr(i32)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum KeyboardKey {
            KEY_NULL = 0,
            $($key = $number,)+
        }

        /// The key of a GLFW number.
        pub fn key_from_i32(key: i32) -> Option<KeyboardKey> {
            match key {
                $($number => Some(KeyboardKey::$key),)+
                _ => None,
            }
        }

        /// The GLFW number of the key at a place.
        pub(crate) fn number(code: KeyCode) -> Option<i32> {
            match code {
                $(KeyCode::$code => Some($number),)+
                _ => None,
            }
        }
    };
}

keys! {
    KEY_APOSTROPHE = 39, Quote;
    KEY_COMMA = 44, Comma;
    KEY_MINUS = 45, Minus;
    KEY_PERIOD = 46, Period;
    KEY_SLASH = 47, Slash;
    KEY_ZERO = 48, Digit0;
    KEY_ONE = 49, Digit1;
    KEY_TWO = 50, Digit2;
    KEY_THREE = 51, Digit3;
    KEY_FOUR = 52, Digit4;
    KEY_FIVE = 53, Digit5;
    KEY_SIX = 54, Digit6;
    KEY_SEVEN = 55, Digit7;
    KEY_EIGHT = 56, Digit8;
    KEY_NINE = 57, Digit9;
    KEY_SEMICOLON = 59, Semicolon;
    KEY_EQUAL = 61, Equal;
    KEY_A = 65, KeyA;
    KEY_B = 66, KeyB;
    KEY_C = 67, KeyC;
    KEY_D = 68, KeyD;
    KEY_E = 69, KeyE;
    KEY_F = 70, KeyF;
    KEY_G = 71, KeyG;
    KEY_H = 72, KeyH;
    KEY_I = 73, KeyI;
    KEY_J = 74, KeyJ;
    KEY_K = 75, KeyK;
    KEY_L = 76, KeyL;
    KEY_M = 77, KeyM;
    KEY_N = 78, KeyN;
    KEY_O = 79, KeyO;
    KEY_P = 80, KeyP;
    KEY_Q = 81, KeyQ;
    KEY_R = 82, KeyR;
    KEY_S = 83, KeyS;
    KEY_T = 84, KeyT;
    KEY_U = 85, KeyU;
    KEY_V = 86, KeyV;
    KEY_W = 87, KeyW;
    KEY_X = 88, KeyX;
    KEY_Y = 89, KeyY;
    KEY_Z = 90, KeyZ;
    KEY_LEFT_BRACKET = 91, BracketLeft;
    KEY_BACKSLASH = 92, Backslash;
    KEY_RIGHT_BRACKET = 93, BracketRight;
    KEY_GRAVE = 96, Backquote;
    KEY_SPACE = 32, Space;
    KEY_ESCAPE = 256, Escape;
    KEY_ENTER = 257, Enter;
    KEY_TAB = 258, Tab;
    KEY_BACKSPACE = 259, Backspace;
    KEY_INSERT = 260, Insert;
    KEY_DELETE = 261, Delete;
    KEY_RIGHT = 262, ArrowRight;
    KEY_LEFT = 263, ArrowLeft;
    KEY_DOWN = 264, ArrowDown;
    KEY_UP = 265, ArrowUp;
    KEY_PAGE_UP = 266, PageUp;
    KEY_PAGE_DOWN = 267, PageDown;
    KEY_HOME = 268, Home;
    KEY_END = 269, End;
    KEY_CAPS_LOCK = 280, CapsLock;
    KEY_SCROLL_LOCK = 281, ScrollLock;
    KEY_NUM_LOCK = 282, NumLock;
    KEY_PRINT_SCREEN = 283, PrintScreen;
    KEY_PAUSE = 284, Pause;
    KEY_F1 = 290, F1;
    KEY_F2 = 291, F2;
    KEY_F3 = 292, F3;
    KEY_F4 = 293, F4;
    KEY_F5 = 294, F5;
    KEY_F6 = 295, F6;
    KEY_F7 = 296, F7;
    KEY_F8 = 297, F8;
    KEY_F9 = 298, F9;
    KEY_F10 = 299, F10;
    KEY_F11 = 300, F11;
    KEY_F12 = 301, F12;
    KEY_LEFT_SHIFT = 340, ShiftLeft;
    KEY_LEFT_CONTROL = 341, ControlLeft;
    KEY_LEFT_ALT = 342, AltLeft;
    KEY_LEFT_SUPER = 343, SuperLeft;
    KEY_RIGHT_SHIFT = 344, ShiftRight;
    KEY_RIGHT_CONTROL = 345, ControlRight;
    KEY_RIGHT_ALT = 346, AltRight;
    KEY_RIGHT_SUPER = 347, SuperRight;
    KEY_KB_MENU = 348, ContextMenu;
    KEY_KP_0 = 320, Numpad0;
    KEY_KP_1 = 321, Numpad1;
    KEY_KP_2 = 322, Numpad2;
    KEY_KP_3 = 323, Numpad3;
    KEY_KP_4 = 324, Numpad4;
    KEY_KP_5 = 325, Numpad5;
    KEY_KP_6 = 326, Numpad6;
    KEY_KP_7 = 327, Numpad7;
    KEY_KP_8 = 328, Numpad8;
    KEY_KP_9 = 329, Numpad9;
    KEY_KP_DECIMAL = 330, NumpadDecimal;
    KEY_KP_DIVIDE = 331, NumpadDivide;
    KEY_KP_MULTIPLY = 332, NumpadMultiply;
    KEY_KP_SUBTRACT = 333, NumpadSubtract;
    KEY_KP_ADD = 334, NumpadAdd;
    KEY_KP_ENTER = 335, NumpadEnter;
    KEY_KP_EQUAL = 336, NumpadEqual;
}

/// The largest key number.
pub(crate) const LAST: usize = 348;

#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    MOUSE_BUTTON_LEFT = 0,
    MOUSE_BUTTON_RIGHT = 1,
    MOUSE_BUTTON_MIDDLE = 2,
    MOUSE_BUTTON_SIDE = 3,
    MOUSE_BUTTON_EXTRA = 4,
    MOUSE_BUTTON_FORWARD = 5,
    MOUSE_BUTTON_BACK = 6,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys keep GLFW's numbers, which the controls' file stores.
    #[test]
    fn keys_go_by_place() {
        assert_eq!(number(KeyCode::KeyA), Some(65));
        assert_eq!(number(KeyCode::NumpadEnter), Some(335));
        assert_eq!(key_from_i32(65), Some(KeyboardKey::KEY_A));
        assert_eq!(key_from_i32(1), None);
        assert_eq!(KeyboardKey::KEY_KB_MENU as usize, LAST);
    }
}
