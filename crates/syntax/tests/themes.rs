use macpad_syntax::SyntaxEngine;

#[test]
fn default_theme_names_are_available() {
    let mut e = SyntaxEngine::load();
    let mut names = e.theme_names();
    names.sort();
    println!("themes: {names:?}");
    println!("current: {}", e.theme_name());
    // The app switches between a dark and a light syntax theme with the UI
    // theme, so both must exist by name.
    for want in ["base16-ocean.dark", "base16-ocean.light"] {
        assert!(e.theme_names().iter().any(|t| t == want), "missing {want}");
    }
    assert!(e.set_theme("base16-ocean.light"), "the light theme loads");
    assert_eq!(e.theme_name(), "base16-ocean.light");
    assert!(!e.set_theme("no-such-theme"), "an unknown name is refused");
}
