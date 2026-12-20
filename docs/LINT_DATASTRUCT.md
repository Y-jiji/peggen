# Object-Oriented Programming Hygiene

+ **GENERAL**
    + foolproof object:
        + note: analyze obj's methods; if obj state taints data, mark the data as opaque
        + note: a driver is given an obj with opaque state and a visible op stream {op_i(method, args)}
        + note: assume a single thread and a single task
        + lint: given any new op, the driver can determine from the op stream whether it breaks a precondition or causes a panic on the current obj state
    + effective publicity:
        + applies to every algebraic product type (struct / class / record).
        + lint: consider each field and each of their published field/method, they must be used in at least one public method.
    + linearizability:
        + lint: concurrent data structures are linearizable
    + unique export:
        + lint: to publish a type/function/etc., either re-export through the super module or publish a submodule directly, never both.
        + lint: only import function for ancestor's siblings in the file/module tree. 
    + function lint: 
        + lint: `>= 6 args` => `SHAME(MANYARG)`
        + lint: `>= 50 lines` => `SHAME(TALLFUNC)`
        + lint: `>= 120 chars` => `SHAME(WIDEFUNC)`
+ **RUST**
    + file / module layout: 
        + `mod` name: one word, or two word `flatcase`
        + either export through `pub use` or `pub mod`, never both
    + module level declaration: 
        + `static` / `const` name should use 1 to 3 word `FLATCASE`
        + `fn` should use 1 to 3 word `flatcase`
    + type and type class: 
        + `struct` / `enum` / `trait` / `type` name : descriptive `CamelCase` with no word count limit
        + `struct` field name : 1 or 2 word `flatcase`; per struct, fields all same length
        + `enum` variant name : 1 or 2 word `CamelCase`; per enum, variants all same length
        + generics type param should be abbrievated `CamelCase` like `Ty`
    + method and variables: 
        + `fn`: 1 or 2 word `flatcase` no need to same length
            + always use `/// ` before func, do not comment in func bodies <= 60 words
        + `let`: 1 or 2 word `flatcase`
