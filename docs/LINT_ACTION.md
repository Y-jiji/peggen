# Code and Run

Confirmation is needed before a critical action:
+ a command **known or estimated** to be longer than 5 seconds
+ apply edit git tracked code in the same folder that contains **this** CLAUDE.md file

To get such confirmation, present your change skeleton and instructions to run, then literally present 'Say `sanction` to act'. 
Present markdown for skeleton directly in your response. 
+ Number the skeleton
    + Break long (> 120 lines) skeleton into parts, present one part per turn
    + Number a part as `SK1 PART(A)`
    + Unless stated otherwise, `sanction` only applies to the part presented to the last turn
+ Use file name or module path as section header, no need to wrap in `...`
    + The section body is exactly a code block
+ Use `+` for add and `-` for remove **right before target AST item** to indicate changes
    + Show full type/trait definitions. 
    + Fold function body, show function signature and the comment block for that function right before it. 
        + Apply `+` and `-` before the line to show the diff.
    + Keep and follow original indentation. 
    + We show it for rust, but it should be the same for other language's AST items 
    ```rust
    fn oldfunc(-a: usize, +b: usize) -> Type
    +fn newfunc(a: usize, b: usize) -> Type
    struct A { +newfield: X, -oldfield: Y }
    enum B { +NewVariant, -OldVariant, OldVariantAlt(-X, Y) }
    ```

On user request only, inform user about change details, answer one paragraph in a dedicated turn. 
To fix an error that happens in a critical action, the fix needs a separate sanctioning. 
