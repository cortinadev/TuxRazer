// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 2: text expansion for the Spanish layout. Expected strokes were
//! checked against `xkbcli how-to-type --layout es --variant winkeys`
//! (see `packaging/qa/check_layout_xkb.py`).

use tuxrazer_core::ErrorKind;
use tuxrazer_remap::compile::expand_text;
use tuxrazer_remap::layout::{Layout, Mod, strokes};

fn es(text: &str) -> String {
    expand_text(text, Some(Layout::Es)).unwrap()
}

#[test]
fn enye_and_uppercase() {
    assert_eq!(es("ñ"), "key(KEY_SEMICOLON)");
    assert_eq!(es("Ñ"), "modify(KEY_LEFTSHIFT, key(KEY_SEMICOLON))");
    assert_eq!(es("Ab"), "modify(KEY_LEFTSHIFT, key(KEY_A)).key(KEY_B)");
}

#[test]
fn altgr_symbols() {
    assert_eq!(es("@"), "modify(KEY_RIGHTALT, key(KEY_2))");
    assert_eq!(es("€"), "modify(KEY_RIGHTALT, key(KEY_E))");
    assert_eq!(es("#"), "modify(KEY_RIGHTALT, key(KEY_3))");
    assert_eq!(es("\\"), "modify(KEY_RIGHTALT, key(KEY_GRAVE))");
    assert_eq!(es("{"), "modify(KEY_RIGHTALT, key(KEY_APOSTROPHE))");
}

#[test]
fn punctuation() {
    assert_eq!(
        es("¿?"),
        "modify(KEY_LEFTSHIFT, key(KEY_EQUAL)).modify(KEY_LEFTSHIFT, key(KEY_MINUS))"
    );
    assert_eq!(es("¡!"), "key(KEY_EQUAL).modify(KEY_LEFTSHIFT, key(KEY_1))");
    assert_eq!(
        es("-_"),
        "key(KEY_SLASH).modify(KEY_LEFTSHIFT, key(KEY_SLASH))"
    );
    assert_eq!(
        es(".:,;"),
        "key(KEY_DOT).modify(KEY_LEFTSHIFT, key(KEY_DOT)).key(KEY_COMMA).modify(KEY_LEFTSHIFT, key(KEY_COMMA))"
    );
    assert_eq!(
        es("<>"),
        "key(KEY_102ND).modify(KEY_LEFTSHIFT, key(KEY_102ND))"
    );
}

#[test]
fn accented_letters_use_dead_keys() {
    assert_eq!(es("á"), "key(KEY_APOSTROPHE).key(KEY_A)");
    assert_eq!(
        es("É"),
        "key(KEY_APOSTROPHE).modify(KEY_LEFTSHIFT, key(KEY_E))"
    );
    assert_eq!(
        es("ü"),
        "modify(KEY_LEFTSHIFT, key(KEY_APOSTROPHE)).key(KEY_U)"
    );
    // dead_circumflex + space = "^", dead_grave + space = "`" (Compose).
    assert_eq!(
        es("^"),
        "modify(KEY_LEFTSHIFT, key(KEY_LEFTBRACE)).key(KEY_SPACE)"
    );
    assert_eq!(es("`"), "key(KEY_LEFTBRACE).key(KEY_SPACE)");
}

#[test]
fn untypeable_characters_are_rejected() {
    for c in ["日", "ß", "ø", "😀", "\u{7}"] {
        let e = expand_text(c, Some(Layout::Es)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Invalid, "{c:?}");
    }
    // Layout unknown (e.g. de): text is refused, not guessed.
    assert_eq!(
        expand_text("a", None).unwrap_err().kind,
        ErrorKind::Unsupported
    );
    assert_eq!(Layout::from_xkb("de"), None);
}

/// BUG: the standalone acute accent and diaeresis are typed as
/// dead key + space, but in the Compose table (en_US/es_ES.UTF-8, also
/// GTK's) `dead_acute space` gives `'` and `dead_diaeresis space` gives `"`.
/// xkb lists `dead_acute dead_acute` → `´` and `dead_diaeresis
/// dead_diaeresis` → `¨`.
#[test]
#[ignore = "BUG: layout.rs types '´'/'¨' as dead key + space, which composes to ' and \""]
fn standalone_acute_and_diaeresis() {
    let acute = (Mod::None, "KEY_APOSTROPHE");
    let diaeresis = (Mod::Shift, "KEY_APOSTROPHE");
    assert_eq!(strokes(Layout::Es, '´'), Some(vec![acute, acute]));
    assert_eq!(strokes(Layout::Es, '¨'), Some(vec![diaeresis, diaeresis]));
}

#[test]
fn xkb_variant_is_ignored_by_layout_detection() {
    // Only the layout is used. es(nodeadkeys) would type "´ " for "´"
    // and break accented letters; TuxRazer cannot tell (informational).
    assert_eq!(Layout::from_xkb("es"), Some(Layout::Es));
    assert_eq!(Layout::from_xkb("us,es"), Some(Layout::Us));
}
