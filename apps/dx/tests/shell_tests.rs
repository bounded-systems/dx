use crate::scopes::shell::Run;
use std::env;

#[test]
fn test_shell_autoswitch() {
    // Setup mock shell environment
    env::set_var("IN_NIX_SHELL", "1");

    // Test auto-switch behavior
    let run = Run {
        attr: String::from(".#pure"),
        pure: false,
        impure: false,
        profile: None,
        switch: false,
        warpify: false,
        args: vec![],
    };

    let result = run.exec();
    assert!(result.is_ok());
}
