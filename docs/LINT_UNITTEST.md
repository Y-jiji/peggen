# Automated Unit Testing Style

+ **GENERAL**
    + Test from user perspective
        + Please only test what the user will use directly
        + Prefer pseudo random fuzz that utilizes all published methods
        + Test case should be much shorter than implementation
    + Avoid tautology
        + Test written after implementation and passes immediately is garbage
        + Remove them immediately after you find such tests
    + No benchmark
        + Profile primitive functions or basic data structures
        + Do not depend on external data
        + Do not benchmark on local machine
+ **RUST**
    + `#[cfg(test)] mod correct { ... }` sibling to tested `struct` for correctness
        + `#[test]` + `fn funcname() { ... }`
    + `#[cfg(test)] mod profile { ... }` sibling to tested `struct` for performance
        + `#[test]` + `#[ignore]` + `fn funcname() { ... }`
    + `#[cfg(test)] mod fixture { ... }` for test-only code shared by tests of multiple types or modules

