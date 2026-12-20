# Object-Oriented Programming Hygiene

+ **GENERAL**
    + foolproof object:
        + note: analyze obj's methods; if obj state taints data, mark the data as opaque
        + note: an opaque value can be considered as a deterministic hash from (obj, method, args) and data's addr
        + note: assume a single thread and a single task
        + note: a driver is given an obj with opaque state and a visible op stream {op_i(method, args)}
        + lint: given any new op, the driver can determine from the op stream whether it breaks a precondition or causes a panic on the current obj state
    + effective publicity:
        + applies to every algebraic product type (struct / class / record).
        + lint: consider each field and each of their published field/method, they must be used in at least one public method.
    + linearizability:
        + lint: concurrent data structures are linearizable
    + unique export:
        + lint: to publish a type/function/etc., either re-export through the super module or publish a submodule directly, never both.
        + lint: only import function for ancestor's siblings in the file/module tree. 
    + comment: 
        + struct/enum/trait/interface/... (type / abstract type):
            + fields, generics, consts, and associated types should be in the block before it
            + functions keeps their comments before their declaration (follow function convention)
            + lint: `>= 6 generics` => `SHAME(MANYGENRICS)`
            + lint: `>= 6 associated types` => `SHAME(MANYASSOCTYPES)`
            + lint: `>= 6 associated const` => `SHAME(MANYCONST)`
            + lint: `>= 12 fields` => `SHAME(MANYFIELDS)`
        + function/const/... (impl / term): main comment block before signature
            + main block: do not repeat comment already in type / abstract type
            + in body: only use short noun phrases (< 5 words) to comment like `// [1] ...`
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
        + `let`: 1 or 2 word `flatcase`
    + comment: always use `/// `, fit below format
        ```
        /// **IDENT** ONE LINE DESC
        /// - `IDENT` ONE LINE DESC
        /// - `@return` ONE LINE DESC
        ```
