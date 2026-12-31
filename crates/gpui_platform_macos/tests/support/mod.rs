// Added to bcui by Mykola Burakov; not part of GPUI.

//! Lets nextest run a test that has no harness.

/// Answers when nextest asks the binary which tests it has, before it runs any.
/// Returns whether that was the question.
pub fn lists_its_test(name: &str) -> bool {
    let asked_for = |flag: &str| std::env::args().any(|argument| argument == flag);
    if !asked_for("--list") {
        return false;
    }
    // Asked a second time, about the ignored tests, it has none.
    if !asked_for("--ignored") {
        println!("{name}: test");
    }
    true
}
