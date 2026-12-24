//! SQL after SQLite's `parse.y` as SQLite builds it by default: one type per nonterminal, its variants the
//! nonterminal's rules. Names, numbers and strings are slices of the input, quotes kept. Operator precedence
//! follows `parse.y`'s `%left` and `%right` lines through variant groups of `Expr`. `docs/BENCH_SQL-SQLLOGICTEST.md`
//! lists where it departs from SQLite. The tree lives in a `Bump`, as sqlite3-parser's does: every type with a
//! lifetime takes `extra = &'a Bump`; the types without one sit in the last block, without `extra`.
use bumpalo::Bump;
use bumpalo::collections::Vec as BVec;
use peggen::peggen;

/// Puts the `#[peggen(…)]` it starts with, whose space is SQL's whitespace, `--` comments and `/* */` comments, and
/// `#[derive(Debug, Clone, PartialEq)]` on each item. The caller writes the attribute, as peggen names a tuple's
/// fields `_0`, `_1`, … in the attribute's hygiene context, which must be the caller's for `_0 = (…)` to bind them.
macro_rules! spaced {
    ($hash:tt $attr:tt $($item:item)*) => {
        $(
            $hash $attr
            #[derive(Debug, Clone, PartialEq)]
            $item
        )*
    };
}

/// Whether an optional keyword is there.
fn flag(found: Option<&str>, _: &mut &Bump) -> bool {
    found.is_some()
}

/// Moves `value` into `bump`: the group closure for a recursive field, in place of `Box::new`.
fn arena<'a, Ty>(value: Ty, bump: &mut &'a Bump) -> &'a Ty {
    Bump::alloc(*bump, value)
}

/// An empty list in `bump`: the start of a repetition, in place of `Vec::new()`.
fn list<'a, Ty>(bump: &mut &'a Bump) -> BVec<'a, Ty> {
    BVec::new_in(*bump)
}

/// Pushes `item` onto `list`: the step of a repetition, in place of `Vec::push`.
fn push<'a, Ty>(list: &mut BVec<'a, Ty>, item: Ty, _: &mut &'a Bump) {
    list.push(item)
}

/// The words of `text`, past SQL's whitespace and comments.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        rest = rest.trim_start_matches(['\t', '\n', '\x0C', '\r', ' ']);
        if let Some(after) = rest.strip_prefix("--") {
            rest = after.find('\n').map_or("", |at| &after[at..]);
            continue;
        }
        if let Some(after) = rest.strip_prefix("/*") {
            rest = after.find("*/").map_or("", |at| &after[at + 2..]);
            continue;
        }
        let size = rest.find(|char: char| !char.is_ascii_alphabetic()).unwrap_or(rest.len());
        if size == 0 {
            return None;
        }
        let word = &rest[..size];
        rest = &rest[size..];
        return Some(word);
    })
}

/// Whether the text `sqlident.py join`'s regex matched holds `NATURAL`, and the kind its words add up to.
fn joinkind(text: &str) -> (bool, JoinKind) {
    let (mut natural, mut left, mut right, mut inner, mut cross) = (false, false, false, false, false);
    for word in words(text) {
        natural |= word.eq_ignore_ascii_case("natural");
        left |= word.eq_ignore_ascii_case("left") || word.eq_ignore_ascii_case("full");
        right |= word.eq_ignore_ascii_case("right") || word.eq_ignore_ascii_case("full");
        inner |= word.eq_ignore_ascii_case("inner");
        cross |= word.eq_ignore_ascii_case("cross");
    }
    let kind = match (left, right, cross, inner) {
        (true, true, _, _) => JoinKind::Full,
        (true, false, _, _) => JoinKind::Left,
        (false, true, _, _) => JoinKind::Right,
        (_, _, true, _) => JoinKind::Cross,
        (_, _, _, true) => JoinKind::Inner,
        _ => JoinKind::Plain,
    };
    (natural, kind)
}

/// The `Operator` that `text` spells: a symbol, or `IS` with `NOT`, `DISTINCT FROM` or both.
fn operator(text: &str, _: &mut &Bump) -> Operator {
    use Operator::*;
    let symbols = [
        ("==", Eq), ("=", Eq), ("!=", Ne), ("<>", Ne), ("<=", Le), (">=", Ge), ("<<", Lshift), (">>", Rshift),
        ("<", Lt), (">", Gt), ("&", Bitand), ("||", Concat), ("|", Bitor), ("+", Plus), ("->>", Arrows),
        ("->", Arrow), ("-", Minus), ("*", Star), ("/", Slash), ("%", Rem),
    ];
    if let Some((_, kind)) = symbols.into_iter().find(|(symbol, _)| *symbol == text) {
        return kind;
    }
    let (mut not, mut distinct) = (false, false);
    for word in words(text) {
        not |= word.eq_ignore_ascii_case("not");
        distinct |= word.eq_ignore_ascii_case("distinct");
    }
    match (not, distinct) {
        (true, true) => Same,
        (false, true) => Distinct,
        (true, false) => Isnot,
        (false, false) => Is,
    }
}

/// Whether `text`, a `likeop`, starts with `NOT`, and its `LIKE_KW` or `MATCH`.
fn likeop(text: &str) -> (bool, LikeOperator) {
    let mut flip = false;
    let mut kind = LikeOperator::Like;
    for word in words(text) {
        flip |= word.eq_ignore_ascii_case("not");
        let kinds = [("glob", LikeOperator::Glob), ("regexp", LikeOperator::Regexp), ("match", LikeOperator::Match)];
        if let Some((_, found)) = kinds.into_iter().find(|(name, _)| word.eq_ignore_ascii_case(name)) {
            kind = found;
        }
    }
    (flip, kind)
}

/// The `Name` of the one name token `text`, by its first character and, for a word, the keyword it is.
fn name(text: &str) -> Name<'_> {
    let any = |words: &[&str]| words.iter().any(|word| text.eq_ignore_ascii_case(word));
    match text.as_bytes().first() {
        Some(b'\'') => Name::Text(text),
        Some(b'"' | b'[' | b'`') => Name::Quoted(text),
        _ if any(&["like", "glob", "regexp", "match"]) => Name::Like(text),
        _ if any(&["window"]) => Name::Window(text),
        _ if any(&["indexed"]) => Name::Indexed(text),
        _ if any(&["cross", "full", "inner", "left", "natural", "outer", "right"]) => Name::Join(text),
        _ => Name::Word(text),
    }
}

/// The `ResolveType` of `insert_cmd`, from its last word: none for `INSERT` alone, `Replace` for `REPLACE`.
fn resolve(text: &str, _: &mut &Bump) -> Option<ResolveType> {
    let last = text.rsplit(|char: char| !char.is_ascii_alphabetic()).next().unwrap_or(text);
    let kinds = [
        ("rollback", ResolveType::Rollback),
        ("abort", ResolveType::Abort),
        ("fail", ResolveType::Fail),
        ("ignore", ResolveType::Ignore),
        ("replace", ResolveType::Replace),
    ];
    kinds.into_iter().find(|(word, _)| last.eq_ignore_ascii_case(word)).map(|(_, kind)| kind)
}

/// What the words of a `joinop` add up to: `LEFT` with `RIGHT` is `Full`, `CROSS` with `INNER` is `Cross`.
#[derive(Debug, Clone, PartialEq)]
pub enum JoinKind { Plain, Inner, Cross, Left, Right, Full }

spaced! {
    #[peggen(
        root, nullable,
        space = r"(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*",
        extra = &'a Bump,
    )]
    /// `input`: commands separated by `;`, empty ones allowed; the last `;` may be absent, as SQLite adds it.
    #[parse(
        (";" ; |_| () ; |_, _| ())*
        _0 = (Command ; list ; push) ((";")+) *
        (";" ; |_| () ; |_, _| ())*
    )]
    pub struct Script<'a>(pub BVec<'a, Command<'a>>);
}

spaced! {
    #[peggen(
        space = r"(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*",
        trim = neither,
        extra = &'a Bump,
    )]
    /// `ecmd`: a statement, maybe explained.
    pub enum Command<'a> {
        /// `EXPLAIN QUERY PLAN cmdx`.
        #[parse(r"(?i-u)explain\b" r"(?i-u)query\b" r"(?i-u)plan\b" _0 = (Statement))]
        Plan(Statement<'a>),
        /// `EXPLAIN cmdx`.
        #[parse(r"(?i-u)explain\b" _0 = (Statement))]
        Explain(Statement<'a>),
        /// `cmdx`.
        #[parse(_0 = (Statement))]
        Plain(Statement<'a>),
    }

    /// `cmd`.
    pub enum Statement<'a> {
        /// `BEGIN transtype trans_opt`: the kind, and the name after `TRANSACTION`.
        #[parse(
            r"(?i-u)begin\b" _0 = (TransactionType ; |found, _| found)?
            _1 = (r"(?i-u)transaction\b" (Name ; |found, _| found)? ; |found, _| found.and_then(|(_, name)| name))?
        )]
        Begin(Option<TransactionType>, Option<Name<'a>>),
        /// `COMMIT|END trans_opt`.
        #[parse(
            r"(?i-u)(?:commit|end)\b"
            _0 = (r"(?i-u)transaction\b" (Name ; |found, _| found)? ; |found, _| found.and_then(|(_, name)| name))?
        )]
        Commit(Option<Name<'a>>),
        /// `ROLLBACK trans_opt`, maybe `TO savepoint_opt nm`: the transaction's name, the savepoint.
        #[parse(
            r"(?i-u)rollback\b"
            _0 = (r"(?i-u)transaction\b" (Name ; |found, _| found)? ; |found, _| found.and_then(|(_, name)| name))?
            _1 = (r"(?i-u)to\b" (r"(?i-u)savepoint\b" ; flag)? Name ; |found, _| found.map(|(_, _, name)| name))?
        )]
        Rollback(Option<Name<'a>>, Option<Name<'a>>),
        /// `SAVEPOINT nm`.
        #[parse(r"(?i-u)savepoint\b" _0 = (Name))]
        Savepoint(Name<'a>),
        /// `RELEASE savepoint_opt nm`.
        #[parse(r"(?i-u)release\b" (r"(?i-u)savepoint\b" ; flag)? _0 = (Name))]
        Release(Name<'a>),
        /// The rules led by `createkw`.
        #[parse(r"(?i-u)create\b" _0 = (Create))]
        Create(Create<'a>),
        /// `DROP TABLE|VIEW|INDEX|TRIGGER ifexists fullname`: what, whether `IF EXISTS`, the name.
        #[parse(
            r"(?i-u)drop\b" _0 = (Object)
            _1 = (r"(?i-u)if\b" % r"(?i-u)exists\b" ; |found, _| found.is_some())? _2 = (QualifiedName)
        )]
        Drop(Object, bool, QualifiedName<'a>),
        /// `select`.
        #[parse(_0 = (Select))]
        Select(Select<'a>),
        /// `with DELETE FROM …`.
        #[parse(_0 = (Delete))]
        Delete(Delete<'a>),
        /// `with UPDATE orconf …`.
        #[parse(_0 = (Update))]
        Update(Update<'a>),
        /// `with insert_cmd INTO …`.
        #[parse(_0 = (Insert))]
        Insert(Insert<'a>),
        /// `VACUUM [nm] vinto`: the schema, the file after `INTO`.
        #[parse(
            r"(?i-u)vacuum\b" _0 = (Name ; |found, _| found)?
            _1 = (r"(?i-u)into\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Vacuum(Option<Name<'a>>, Option<Expr<'a>>),
        /// `PRAGMA nm dbnm`, maybe with a value after `EQ` or in `LP RP`.
        #[parse(r"(?i-u)pragma\b" _0 = (QualifiedName) _1 = (PragmaBody ; |found, _| found)?)]
        Pragma(QualifiedName<'a>, Option<PragmaBody<'a>>),
        /// `ATTACH database_kw_opt expr AS expr key_opt`.
        #[parse(
            r"(?i-u)attach\b" (r"(?i-u)database\b" ; flag)? _0 = (Expr) r"(?i-u)as\b" _1 = (Expr)
            _2 = (r"(?i-u)key\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Attach(Expr<'a>, Expr<'a>, Option<Expr<'a>>),
        /// `DETACH database_kw_opt expr`.
        #[parse(r"(?i-u)detach\b" (r"(?i-u)database\b" ; flag)? _0 = (Expr))]
        Detach(Expr<'a>),
        /// `REINDEX [nm dbnm]`.
        #[parse(r"(?i-u)reindex\b" _0 = (QualifiedName ; |found, _| found)?)]
        Reindex(Option<QualifiedName<'a>>),
        /// `ANALYZE [nm dbnm]`.
        #[parse(r"(?i-u)analyze\b" _0 = (QualifiedName ; |found, _| found)?)]
        Analyze(Option<QualifiedName<'a>>),
        /// The rules led by `ALTER TABLE fullname`.
        #[parse(r"(?i-u)alter\b" r"(?i-u)table\b" _0 = (QualifiedName) _1 = (AlterTable))]
        Alter(QualifiedName<'a>, AlterTable<'a>),
    }

    /// The rules led by `createkw`.
    pub enum Create<'a> {
        /// `temp TABLE ifnotexists nm dbnm create_table_args`: `TEMP`, `IF NOT EXISTS`, the name, the body.
        #[parse(
            _0 = (r"(?i-u)temp(?:orary)?\b" ; flag)? r"(?i-u)table\b"
            _1 = (r"(?i-u)if\b" % r"(?i-u)not\b" r"(?i-u)exists\b" ; |found, _| found.is_some())?
            _2 = (QualifiedName) _3 = (TableBody)
        )]
        Table(bool, bool, QualifiedName<'a>, TableBody<'a>),
        /// `temp VIEW ifnotexists nm dbnm eidlist_opt AS select`: `eidlist` as bare names, as `parse.y` rejects
        /// `COLLATE` and `sortorder` there.
        #[parse(
            _0 = (r"(?i-u)temp(?:orary)?\b" ; flag)? r"(?i-u)view\b"
            _1 = (r"(?i-u)if\b" % r"(?i-u)not\b" r"(?i-u)exists\b" ; |found, _| found.is_some())?
            _2 = (QualifiedName) _3 = ("(" (Name ; list ; push) "," + ")" ; |found, _| found)?
            r"(?i-u)as\b" _4 = (Select)
        )]
        View(bool, bool, QualifiedName<'a>, Option<BVec<'a, Name<'a>>>, Select<'a>),
        /// `uniqueflag INDEX ifnotexists nm dbnm ON nm LP sortlist RP where_opt`: `UNIQUE`, `IF NOT EXISTS`, the
        /// name, the table, the columns, the condition.
        #[parse(
            _0 = (r"(?i-u)unique\b" ; flag)? r"(?i-u)index\b"
            _1 = (r"(?i-u)if\b" % r"(?i-u)not\b" r"(?i-u)exists\b" ; |found, _| found.is_some())?
            _2 = (QualifiedName) r"(?i-u)on\b" _3 = (Name) "(" _4 = (SortedColumn ; list ; push) "," + ")"
            _5 = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Index(bool, bool, QualifiedName<'a>, Name<'a>, BVec<'a, SortedColumn<'a>>, Option<Expr<'a>>),
        /// `trigger_decl BEGIN trigger_cmd_list END`.
        #[parse(_0 = (Trigger))]
        Trigger(Trigger<'a>),
        /// `create_vtab`, maybe with `LP vtabarglist RP`: `IF NOT EXISTS`, the name, the module, its arguments.
        #[parse(
            r"(?i-u)virtual\b" r"(?i-u)table\b"
            _0 = (r"(?i-u)if\b" % r"(?i-u)not\b" r"(?i-u)exists\b" ; |found, _| found.is_some())?
            _1 = (QualifiedName) r"(?i-u)using\b" _2 = (Name)
            _3 = ("(" (ModuleToken ; list ; push) * ")" ; |found, bump| found.map(|tokens: BVec<'a, ModuleToken<'a>>| {
                let bump: &'a Bump = *bump;
                let parts = tokens.split(|token| *token == ModuleToken::Comma);
                let parts = parts.map(|part| ModuleArgument(BVec::from_iter_in(part.iter().cloned(), bump)));
                BVec::from_iter_in(parts, bump)
            }))?
        )]
        Virtual(bool, QualifiedName<'a>, Name<'a>, Option<BVec<'a, ModuleArgument<'a>>>),
    }

    /// `trigger_decl BEGIN trigger_cmd_list END`.
    #[parse(
        temp = (r"(?i-u)temp(?:orary)?\b" ; flag)? r"(?i-u)trigger\b"
        safe = (r"(?i-u)if\b" % r"(?i-u)not\b" r"(?i-u)exists\b" ; |found, _| found.is_some())?
        name = (QualifiedName) time = (TriggerTime ; |found, _| found)? kind = (TriggerEvent) r"(?i-u)on\b"
        host = (QualifiedName)
        each = (r"(?i-u)for\b" r"(?i-u)each\b" r"(?i-u)row\b" ; |found, _| found.is_some())?
        when = (r"(?i-u)when\b" Expr ; |found, _| found.map(|(_, value)| value))?
        r"(?i-u)begin\b" body = (TriggerCommand ";" ; list ; push)+ r"(?i-u)end\b"
    )]
    pub struct Trigger<'a> {
        /// `TEMP`.
        pub temp: bool,
        /// `IF NOT EXISTS`.
        pub safe: bool,
        /// The trigger's name.
        pub name: QualifiedName<'a>,
        /// `trigger_time`.
        pub time: Option<TriggerTime>,
        /// `trigger_event`.
        pub kind: TriggerEvent<'a>,
        /// The table after `ON`.
        pub host: QualifiedName<'a>,
        /// `FOR EACH ROW`.
        pub each: bool,
        /// `when_clause`.
        pub when: Option<Expr<'a>>,
        /// `trigger_cmd_list`.
        pub body: BVec<'a, TriggerCommand<'a>>,
    }

    /// `trigger_event`.
    pub enum TriggerEvent<'a> {
        #[parse(r"(?i-u)delete\b")]
        Delete,
        #[parse(r"(?i-u)insert\b")]
        Insert,
        /// `UPDATE OF idlist`.
        #[parse(r"(?i-u)update\b" r"(?i-u)of\b" _0 = (Name ; list ; push) "," +)]
        Columns(BVec<'a, Name<'a>>),
        #[parse(r"(?i-u)update\b")]
        Update,
    }

    /// `trigger_cmd`.
    pub enum TriggerCommand<'a> {
        /// `UPDATE orconf xfullname SET setlist from where_opt`: `tridxby` empty, as `parse.y` rejects the others.
        #[parse(
            r"(?i-u)update\b" _0 = (r"(?i-u)or\b" ResolveType ; |found, _| found.map(|(_, value)| value))?
            _1 = (AliasedName) r"(?i-u)set\b" _2 = (Set ; list ; push) "," +
            _3 = (r"(?i-u)from\b" FromClause ; |found, _| found.map(|(_, value)| value))?
            _4 = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Update(Option<ResolveType>, AliasedName<'a>, BVec<'a, Set<'a>>, Option<FromClause<'a>>, Option<Expr<'a>>),
        /// `insert_cmd INTO xfullname idlist_opt select upsert`.
        #[parse(
            _0 = (
                r"(?x)
                    (?i-u:insert)(?-u:\b)
                    (?:
                        (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                        (?i-u:or)(?-u:\b)
                        (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                        (?i-u:rollback|abort|fail|ignore|replace)(?-u:\b)
                    )?
                    | (?i-u:replace)(?-u:\b)
                "
                ; resolve
            ) r"(?i-u)into\b" _1 = (AliasedName)
            _2 = ("(" (Name ; list ; push) "," + ")" ; |found, _| found)?
            _3 = (Select) _4 = (Upsert ; |found, _| found)?
        )]
        Insert(Option<ResolveType>, AliasedName<'a>, Option<BVec<'a, Name<'a>>>, Select<'a>, Option<Upsert<'a>>),
        /// `DELETE FROM xfullname where_opt`: `tridxby` empty.
        #[parse(
            r"(?i-u)delete\b" r"(?i-u)from\b" _0 = (AliasedName)
            _1 = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Delete(AliasedName<'a>, Option<Expr<'a>>),
        /// `select`.
        #[parse(_0 = (Select))]
        Select(Select<'a>),
    }

    /// `create_table_args`.
    pub enum TableBody<'a> {
        /// `LP columnlist conslist_opt RP table_option_set`.
        #[parse(
            "(" _0 = (ColumnDefinition ; list ; push) "," +
            _1 = (
                "," (TableConstraint ; list ; push) (",")? +
                ; |found, bump| found.unwrap_or_else(|| list(bump))
            )?
            ")" _2 = (TableOption ; list ; push) "," *
        )]
        Columns(BVec<'a, ColumnDefinition<'a>>, BVec<'a, TableConstraint<'a>>, BVec<'a, TableOption>),
        /// `AS select`.
        #[parse(r"(?i-u)as\b" _0 = (Select))]
        Select(Select<'a>),
    }

    /// `columnname carglist`: the name, `typetoken`, the constraints.
    #[parse(_0 = (Name) _1 = (Type ; |found, _| found)? _2 = (ColumnConstraint ; list ; push) *)]
    pub struct ColumnDefinition<'a>(pub Name<'a>, pub Option<Type<'a>>, pub BVec<'a, ColumnConstraint<'a>>);

    /// `typetoken`: the words of `typename`, `GENERATED` among them where Lemon falls back to `ID`; the size.
    #[parse(
        _0 = (Name@{Word, Like, Window, Quoted, Text} ; list ; push) + _1 = (TypeSize ; |found, _| found)?
    )]
    pub struct Type<'a>(pub BVec<'a, Name<'a>>, pub Option<TypeSize<'a>>);

    /// `LP signed RP` and `LP signed COMMA signed RP`.
    pub enum TypeSize<'a> {
        #[parse("(" _0 = (Signed) ")")]
        Max(Signed<'a>),
        #[parse("(" _0 = (Signed) "," _1 = (Signed) ")")]
        Pair(Signed<'a>, Signed<'a>),
    }

    /// `plus_num` and `minus_num`: the sign, the number, an `INTEGER` or `FLOAT` without `_`.
    #[parse(
        _0 = (r"[-+]" ; |found, _| found)?
        _1 = (
            r"(?x)
            0[xX][0-9A-Fa-f]+(?-u:\b)
            | [0-9]+\.[0-9]+(?:[eE][+-]?[0-9]+)?(?-u:\b)
            | [0-9]+\.(?:[eE][+-]?[0-9]+(?-u:\b)|(?-u:\B))
            | [0-9]+(?:[eE][+-]?[0-9]+)?(?-u:\b)
            | \.[0-9]+(?:[eE][+-]?[0-9]+)?(?-u:\b)
            "
        )
    )]
    pub struct Signed<'a>(pub Option<&'a str>, pub &'a str);

    /// `ccons`.
    pub enum ColumnConstraint<'a> {
        /// `CONSTRAINT nm`: names the constraint after it.
        #[parse(r"(?i-u)constraint\b" _0 = (Name))]
        Name(Name<'a>),
        /// The `DEFAULT` rules.
        #[parse(r"(?i-u)default\b" _0 = (DefaultValue))]
        Default(DefaultValue<'a>),
        /// `NULL onconf`.
        #[parse(
            r"(?i-u)null\b"
            _0 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Null(Option<ResolveType>),
        /// `NOT NULL onconf`.
        #[parse(
            r"(?i-u)not\b" r"(?i-u)null\b"
            _0 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Required(Option<ResolveType>),
        /// `PRIMARY KEY sortorder onconf autoinc`.
        #[parse(
            r"(?i-u)primary\b" r"(?i-u)key\b" _0 = (SortOrder ; |found, _| found)?
            _1 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
            _2 = (r"(?i-u)autoincrement\b" ; flag)?
        )]
        Primary(Option<SortOrder>, Option<ResolveType>, bool),
        /// `UNIQUE onconf`.
        #[parse(
            r"(?i-u)unique\b"
            _0 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Unique(Option<ResolveType>),
        /// `CHECK LP expr RP`.
        #[parse(r"(?i-u)check\b" "(" _0 = (Expr) ")")]
        Check(Expr<'a>),
        /// `REFERENCES nm eidlist_opt refargs`.
        #[parse(_0 = (ForeignKeyClause))]
        References(ForeignKeyClause<'a>),
        /// `defer_subclause`.
        #[parse(_0 = (DeferSubclause))]
        Defer(DeferSubclause),
        /// `COLLATE ids`.
        #[parse(r"(?i-u)collate\b" _0 = (Name@{Word, Like, Window, Quoted, Text}))]
        Collate(Name<'a>),
        /// `GENERATED ALWAYS AS generated` and `AS generated`: the expression, then `ID`, as `STORED`.
        #[parse(
            (r"(?i-u)generated\b" r"(?i-u)always\b" ; |_, _| ())? r"(?i-u)as\b" "(" _0 = (Expr) ")"
            _1 = (Name@{Word, Like, Window, Quoted} ; |found, _| found)?
        )]
        Generated(Expr<'a>, Option<Name<'a>>),
    }

    /// What follows `DEFAULT`.
    pub enum DefaultValue<'a> {
        /// `term`.
        #[parse(_0 = (Literal))]
        Literal(Literal<'a>),
        /// `PLUS term`, `MINUS term`.
        #[parse(_0 = (UnaryOperator@{Positive, Negative}) _1 = (Literal))]
        Signed(UnaryOperator, Literal<'a>),
        /// `LP expr RP`.
        #[parse("(" _0 = (Expr) ")")]
        Parens(Expr<'a>),
        /// `id`.
        #[parse(_0 = (Name@{Word, Like, Window, Quoted, Indexed}))]
        Id(Name<'a>),
    }

    /// `REFERENCES nm eidlist_opt refargs`: the table, its columns as bare names, the actions.
    #[parse(
        r"(?i-u)references\b" _0 = (Name) _1 = ("(" (Name ; list ; push) "," + ")" ; |found, _| found)?
        _2 = (RefArg ; list ; push) *
    )]
    pub struct ForeignKeyClause<'a>(pub Name<'a>, pub Option<BVec<'a, Name<'a>>>, pub BVec<'a, RefArg<'a>>);

    /// `refarg`.
    pub enum RefArg<'a> {
        /// `MATCH nm`.
        #[parse(r"(?i-u)match\b" _0 = (Name))]
        Match(Name<'a>),
        /// `ON DELETE refact`.
        #[parse(r"(?i-u)on\b" r"(?i-u)delete\b" _0 = (RefAct))]
        Delete(RefAct),
        /// `ON UPDATE refact`.
        #[parse(r"(?i-u)on\b" r"(?i-u)update\b" _0 = (RefAct))]
        Update(RefAct),
        /// `ON INSERT refact`.
        #[parse(r"(?i-u)on\b" r"(?i-u)insert\b" _0 = (RefAct))]
        Insert(RefAct),
    }

    /// `tcons`.
    pub enum TableConstraint<'a> {
        /// `CONSTRAINT nm`: names the constraint after it.
        #[parse(r"(?i-u)constraint\b" _0 = (Name))]
        Name(Name<'a>),
        /// `PRIMARY KEY LP sortlist autoinc RP onconf`.
        #[parse(
            r"(?i-u)primary\b" r"(?i-u)key\b" "(" _0 = (SortedColumn ; list ; push) ","+
            _1 = (r"(?i-u)autoincrement\b" ; flag)? ")"
            _2 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Primary(BVec<'a, SortedColumn<'a>>, bool, Option<ResolveType>),
        /// `UNIQUE LP sortlist RP onconf`.
        #[parse(
            r"(?i-u)unique\b" "(" _0 = (SortedColumn ; list ; push) "," + ")"
            _1 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Unique(BVec<'a, SortedColumn<'a>>, Option<ResolveType>),
        /// `CHECK LP expr RP onconf`.
        #[parse(
            r"(?i-u)check\b" "(" _0 = (Expr) ")"
            _1 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        Check(Expr<'a>, Option<ResolveType>),
        /// `FOREIGN KEY LP eidlist RP REFERENCES … defer_subclause_opt`: `eidlist` as bare names.
        #[parse(
            r"(?i-u)foreign\b" r"(?i-u)key\b" "(" _0 = (Name ; list ; push) "," + ")"
            _1 = (ForeignKeyClause) _2 = (DeferSubclause ; |found, _| found)?
        )]
        Foreign(BVec<'a, Name<'a>>, ForeignKeyClause<'a>, Option<DeferSubclause>),
    }

    /// A `sortlist` item, `expr sortorder nulls`.
    #[parse(_0 = (Expr) _1 = (SortOrder ; |found, _| found)? _2 = (NullsOrder ; |found, _| found)?)]
    pub struct SortedColumn<'a>(pub Expr<'a>, pub Option<SortOrder>, pub Option<NullsOrder>);

    /// `select`: the `WITH` clause, then `selectnowith`.
    #[parse(_0 = (With ; |found, _| found)? _1 = (Compound))]
    pub struct Select<'a>(pub Option<With<'a>>, pub Compound<'a>);

    /// `WITH [RECURSIVE] wqlist`: whether `RECURSIVE`, the tables.
    #[parse(
        r"(?i-u)with\b" _0 = (r"(?i-u)recursive\b" ; flag)? _1 = (CommonTableExpr ; list ; push) "," +
    )]
    pub struct With<'a>(pub bool, pub BVec<'a, CommonTableExpr<'a>>);

    /// `wqitem`: the name, its columns as bare names, `wqas`, the select.
    #[parse(
        _0 = (Name) _1 = ("(" (Name ; list ; push) "," + ")" ; |found, _| found)? _2 = (Materialized)
        "(" _3 = (Select) ")"
    )]
    pub struct CommonTableExpr<'a>(pub Name<'a>, pub Option<BVec<'a, Name<'a>>>, pub Materialized, pub Select<'a>);

    /// `selectnowith` from its first `oneselect` on: `parse.y` rejects `ORDER BY` and `LIMIT` on any `oneselect`
    /// except the last, and `values` has neither.
    pub enum Compound<'a> {
        /// The rules led by `SELECT`, up to `window_clause`, then what follows.
        #[parse(_0 = (SelectCore) _1 = (Continuation ; |found, _| found)?)]
        Select(SelectCore<'a>, Option<Continuation<'a>>),
        /// `values` and `mvalues`: each row; then `multiselect_op` and the rest, if any.
        #[parse(
            r"(?i-u)values\b" _0 = ("(" (Expr ; list ; push) "," + ")" ; list ; push) "," +
            _1 = (CompoundOperator Compound ; |found, bump| found.map(|(kind, rest)| (kind, arena(rest, bump))))?
        )]
        Values(BVec<'a, BVec<'a, Expr<'a>>>, Option<(CompoundOperator, &'a Compound<'a>)>),
    }

    /// What follows a `SELECT` up to its `window_clause`.
    pub enum Continuation<'a> {
        /// `multiselect_op`, then the rest.
        #[parse(_0 = (CompoundOperator) _1 = (Compound ; arena))]
        Compound(CompoundOperator, &'a Compound<'a>),
        /// `ORDER BY sortlist limit_opt`, as this `SELECT` is the last.
        #[parse(
            r"(?i-u)order\b" r"(?i-u)by\b" _0 = (SortedColumn ; list ; push) "," + _1 = (Limit ; |found, _| found)?
        )]
        Ordering(BVec<'a, SortedColumn<'a>>, Option<Limit<'a>>),
        /// `limit`, as this `SELECT` is the last.
        #[parse(_0 = (Limit))]
        Limiting(Limit<'a>),
    }

    /// `SELECT distinct selcollist from where_opt groupby_opt having_opt [window_clause]`.
    #[parse(
        r"(?i-u)select\b" uniq = (Distinctness ; |found, _| found)? cols = (ResultColumn ; list ; push) "," +
        from = (r"(?i-u)from\b" FromClause ; |found, _| found.map(|(_, value)| value))?
        cond = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        keys = (
            r"(?i-u)group\b" r"(?i-u)by\b" (Expr ; list ; push) "," +
            ; |found, _| found.map(|(_, _, list)| list)
        )?
        have = (r"(?i-u)having\b" Expr ; |found, _| found.map(|(_, value)| value))?
        wins = (
            r"(?i-u)window\b" (WindowDef ; list ; push) "," + ; |found, _| found.map(|(_, list)| list)
        )?
    )]
    pub struct SelectCore<'a> {
        /// `distinct`.
        pub uniq: Option<Distinctness>,
        /// `selcollist`.
        pub cols: BVec<'a, ResultColumn<'a>>,
        /// `from`.
        pub from: Option<FromClause<'a>>,
        /// `where_opt`.
        pub cond: Option<Expr<'a>>,
        /// `groupby_opt`.
        pub keys: Option<BVec<'a, Expr<'a>>>,
        /// `having_opt`.
        pub have: Option<Expr<'a>>,
        /// `window_clause`.
        pub wins: Option<BVec<'a, WindowDef<'a>>>,
    }

    /// A `selcollist` item.
    pub enum ResultColumn<'a> {
        /// `STAR`.
        #[parse("*")]
        Star,
        /// `nm DOT STAR`.
        #[parse(_0 = (Name) "." "*")]
        Table(Name<'a>),
        /// `expr as`, the alias never `Alias::Operator`.
        #[parse(_0 = (Expr) _1 = (Alias@{Explicit, Implicit} ; |found, _| found)?)]
        Value(Expr<'a>, Option<Alias<'a>>),
    }

    /// `as`.
    pub enum Alias<'a> {
        /// `AS nm`.
        #[parse(r"(?i-u)as\b" _0 = (Name))]
        Explicit(Name<'a>),
        /// `ids` other than `LIKE_KW`, `MATCH` and `window`.
        #[parse(_0 = (Name@{Word, Quoted, Text}))]
        Implicit(Name<'a>),
        /// `LIKE_KW` or `MATCH` as `ids`: only after a table, as SQLite reads them after an expression as the operator.
        #[parse(_0 = (Name@{Like}))]
        Operator(Name<'a>),
    }

    /// `seltablist`: the first table, then each later one with its `joinop` and `on_using`. The first has no
    /// `on_using`, as `sqlite3SrcListAppendFromTerm` rejects it: `ON` or `USING` right after it fails the input, as
    /// Lemon reads it as `on_using` there, an upsert's `ON CONFLICT` too.
    #[parse(
        _0 = (SelectTable) (r"(?i-u)(?:on|using)\b" % r"[^\s\S]" ; |_, _| ())?
        _1 = (
            JoinOperator SelectTable (JoinConstraint ; |found, _| found)?
            ; list ; |list, kind, table, rule, _| list.push((kind, table, rule))
        ) *
    )]
    pub struct FromClause<'a>(
        pub SelectTable<'a>,
        pub BVec<'a, (JoinOperator, SelectTable<'a>, Option<JoinConstraint<'a>>)>,
    );

    /// A `seltablist` item, with its `as`.
    pub enum SelectTable<'a> {
        /// `nm dbnm LP exprlist RP as`.
        #[parse(
            _0 = (QualifiedName) "(" _1 = (Expr ; list ; push) "," * ")" _2 = (Alias ; |found, _| found)?
        )]
        Function(QualifiedName<'a>, BVec<'a, Expr<'a>>, Option<Alias<'a>>),
        /// `nm dbnm as [indexed_by]`.
        #[parse(_0 = (QualifiedName) _1 = (Alias ; |found, _| found)? _2 = (Indexed ; |found, _| found)?)]
        Table(QualifiedName<'a>, Option<Alias<'a>>, Option<Indexed<'a>>),
        /// `LP select RP as`.
        #[parse("(" _0 = (Select ; arena) ")" _1 = (Alias ; |found, _| found)?)]
        Select(&'a Select<'a>, Option<Alias<'a>>),
        /// `LP seltablist RP as`.
        #[parse("(" _0 = (FromClause ; arena) ")" _1 = (Alias ; |found, _| found)?)]
        Nested(&'a FromClause<'a>, Option<Alias<'a>>),
    }

    /// `on_using`.
    pub enum JoinConstraint<'a> {
        #[parse(r"(?i-u)on\b" _0 = (Expr))]
        On(Expr<'a>),
        #[parse(r"(?i-u)using\b" "(" _0 = (Name ; list ; push) "," + ")")]
        Using(BVec<'a, Name<'a>>),
    }

    /// `indexed_by` and `tridxby`: `INDEXED BY nm`, `NOT INDEXED`.
    pub enum Indexed<'a> {
        #[parse(r"(?i-u)indexed\b" r"(?i-u)by\b" _0 = (Name))]
        By(Name<'a>),
        #[parse(r"(?i-u)not\b" r"(?i-u)indexed\b")]
        Not,
    }

    /// `limit_opt`.
    pub enum Limit<'a> {
        /// `LIMIT expr OFFSET expr`.
        #[parse(r"(?i-u)limit\b" _0 = (Expr) r"(?i-u)offset\b" _1 = (Expr))]
        Offset(Expr<'a>, Expr<'a>),
        /// `LIMIT expr COMMA expr`: the offset, then the count.
        #[parse(r"(?i-u)limit\b" _0 = (Expr) "," _1 = (Expr))]
        Comma(Expr<'a>, Expr<'a>),
        /// `LIMIT expr`.
        #[parse(r"(?i-u)limit\b" _0 = (Expr))]
        Count(Expr<'a>),
    }

    /// `windowdefn`: `nm AS LP window RP`.
    #[parse(_0 = (Name) r"(?i-u)as\b" _1 = (Window))]
    pub struct WindowDef<'a>(pub Name<'a>, pub Window<'a>);

    /// `LP window RP`: the base window, never `partition`, `range`, `rows` or `groups`, as Lemon reads those as
    /// keywords there; `PARTITION BY`; `ORDER BY`; the frame. `sqlident.py word partition range rows groups` prints
    /// the regex of the base's words.
    #[parse(
        "("
        _0 = (
            r#"(?x)
    (?i-u:(?:a(?:d(?:d[$0-9_a-z]|[$0-9_a-ce-z])|l(?:l[$0-9_a-z]|t(?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|
    [$0-9_a-km-su-z])|n(?:d[$0-9_a-z]|[$0-9_a-ce-z])|s[$0-9_a-z]|u(?:t(?:o(?:i(?:n(?:c(?:r(?:e(?:m(?:e(?:n(?:t
    [$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-mo-z])|[$0-9_a-df-z])|[$0-9_a-ln-z])|[$0-9_a-df-z])|[$0-9_a-qs-z])|
    [$0-9_a-bd-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-np-z])|[$0-9_a-su-z])|[$0-9_a-ce-kmo-rtv-z])|b(?:e(?:t(?:
    w(?:e(?:e(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-df-z])|[$0-9_a-df-z])|[$0-9_a-vx-z])|[$0-9_a-su-z])|
    [$0-9_a-df-z])|c(?:a(?:s(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-rt-z])|h(?:e(?:c(?:k[$0-9_a-z]|[$0-9_a-jl-z])|
    [$0-9_a-bd-z])|[$0-9_a-df-z])|o(?:l(?:l(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_b-z])|
    [$0-9_a-km-z])|m(?:m(?:i(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-hj-z])|[$0-9_a-ln-z])|n(?:s(?:t(?:r(?:a(?:i(?:n
    (?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-su-z])|
    [$0-9_a-rt-z])|[$0-9_a-ko-z])|r(?:e(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_b-z])|o(?:s(?:s
    [$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-rt-z])|[$0-9_a-df-np-z])|[$0-9_b-gi-np-qs-z])|d(?:e(?:f(?:a(?:u(?:l(?:t
    [$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-km-z])|[$0-9_a-tv-z])|e(?:r(?:r(?:a(?:b(?:l(?:e[$0-9_a-z]|[$0-9_a-df-z])|
    [$0-9_a-km-z])|[$0-9_ac-z])|[$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-qs-z])|[$0-9_b-df-z])|l(?:e(?:t(?:e[$0-9_a-z]|
    [$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_a-df-z])|[$0-9_a-eg-km-z])|i(?:s(?:t(?:i(?:n(?:c(?:t[$0-9_a-z]|
    [$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-su-z])|[$0-9_a-rt-z])|r(?:o(?:p[$0-9_a-z]|
    [$0-9_a-oq-z])|[$0-9_a-np-z])|[$0-9_a-df-hj-qs-z])|e(?:l(?:s(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-rt-z])|s(?:c
    (?:a(?:p(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-oq-z])|[$0-9_b-z])|[$0-9_a-bd-z])|x(?:c(?:e(?:p(?:t[$0-9_a-z]|
    [$0-9_a-su-z])|[$0-9_a-oq-z])|[$0-9_a-df-z])|i(?:s(?:t(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-su-z])|
    [$0-9_a-rt-z])|[$0-9_a-bd-hj-z])|[$0-9_a-km-rt-wy-z])|f(?:o(?:r(?:e(?:i(?:g(?:n[$0-9_a-z]|[$0-9_a-mo-z])|
    [$0-9_a-fh-z])|[$0-9_a-hj-z])|[$0-9_a-df-z])|[$0-9_a-qs-z])|r(?:o(?:m[$0-9_a-z]|[$0-9_a-ln-z])|[$0-9_a-np-z])|
    u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|[$0-9_a-np-qs-tv-z])|g(?:l(?:o(?:b[$0-9_a-z]|[$0-9_ac-z])|
    [$0-9_a-np-z])|r(?:o(?:u(?:p(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-oq-z])|[$0-9_a-tv-z])|[$0-9_a-np-z])|
    [$0-9_a-km-qs-z])|h(?:a(?:v(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-uw-z])|
    [$0-9_b-z])|i(?:n(?:d(?:e(?:x(?:e(?:d[$0-9_a-z]|[$0-9_a-ce-z])|[$0-9_a-df-z])|[$0-9_a-wy-z])|[$0-9_a-df-z])|n
    (?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|s(?:e(?:r(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-qs-z])|
    [$0-9_a-df-z])|t(?:e(?:r(?:s(?:e(?:c(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-df-z])|[$0-9_a-rt-z])
    |[$0-9_a-qs-z])|o[$0-9_a-z]|[$0-9_a-df-np-z])|[$0-9_a-ce-mo-ru-z])|s(?:n(?:u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|
    [$0-9_a-km-z])|[$0-9_a-tv-z])|[$0-9_a-mo-z])|[$0-9_a-mo-rt-z])|j(?:o(?:i(?:n[$0-9_a-z]|[$0-9_a-mo-z])|
    [$0-9_a-hj-z])|[$0-9_a-np-z])|l(?:e(?:f(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-eg-z])|i(?:k(?:e[$0-9_a-z]|
    [$0-9_a-df-z])|m(?:i(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-hj-z])|[$0-9_a-jln-z])|[$0-9_a-df-hj-z])|m(?:a(?:t
    (?:c(?:h[$0-9_a-z]|[$0-9_a-gi-z])|[$0-9_a-bd-z])|[$0-9_a-su-z])|[$0-9_b-z])|n(?:a(?:t(?:u(?:r(?:a(?:l
    [$0-9_a-z]|[$0-9_a-km-z])|[$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-tv-z])|[$0-9_a-su-z])|o(?:t(?:h(?:i(?:n(?:g
    [$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|n(?:u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|
    [$0-9_a-tv-z])|[$0-9_a-gi-mo-z])|[$0-9_a-su-z])|u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|
    [$0-9_b-np-tv-z])|o(?:n[$0-9_a-z]|r(?:d(?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|[$0-9_a-ce-z])|u(?:t
    (?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_a-mo-qs-tv-z])|p(?:a(?:r(?:t(?:i(?:t(?:i
    (?:o(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-np-z])|[$0-9_a-hj-z])|[$0-9_a-su-z])|[$0-9_a-hj-z])|[$0-9_a-su-z])|
    [$0-9_a-qs-z])|r(?:i(?:m(?:a(?:r(?:y[$0-9_a-z]|[$0-9_a-xz])|[$0-9_a-qs-z])|[$0-9_b-z])|[$0-9_a-ln-z])|
    [$0-9_a-hj-z])|[$0-9_b-qs-z])|r(?:a(?:n(?:g(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-fh-z])|[$0-9_a-mo-z])|e(?:f
    (?:e(?:r(?:e(?:n(?:c(?:e(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-df-z])|[$0-9_a-bd-z])|[$0-9_a-mo-z])|
    [$0-9_a-df-z])|[$0-9_a-qs-z])|[$0-9_a-df-z])|g(?:e(?:x(?:p[$0-9_a-z]|[$0-9_a-oq-z])|[$0-9_a-wy-z])|
    [$0-9_a-df-z])|t(?:u(?:r(?:n(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-mo-z])
    |[$0-9_a-qs-z])|[$0-9_a-tv-z])|[$0-9_a-eh-su-z])|i(?:g(?:h(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-gi-z])|
    [$0-9_a-fh-z])|o(?:w(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-vx-z])|[$0-9_b-df-hj-np-z])|s(?:e(?:l(?:e(?:c(?:t
    [$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-df-z])|t[$0-9_a-z]|[$0-9_a-km-su-z])|[$0-9_a-df-z])|t(?:a(?:b
    (?:l(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-km-z])|[$0-9_ac-z])|h(?:e(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-df-z]
    )|o[$0-9_a-z]|r(?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-np-z])|[$0-9_a-hj-z])|
    [$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_b-z])|[$0-9_a-rt-z])|[$0-9_a-mo-z])|[$0-9_b-z])|[$0-9_b-gi-np-qs-z])|u(?:n
    (?:i(?:o(?:n[$0-9_a-z]|[$0-9_a-mo-z])|q(?:u(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-tv-z])|[$0-9_a-npr-z])|
    [$0-9_a-hj-z])|p(?:d(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_b-z])|[$0-9_a-ce-z])|s(?:i(?:n
    (?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-moq-rt-z])|v(?:a(?:l(?:u(?:e(?:s[$0-9_a-z]
    |[$0-9_a-rt-z])|[$0-9_a-df-z])|[$0-9_a-tv-z])|[$0-9_a-km-z])|[$0-9_b-z])|w(?:h(?:e(?:n[$0-9_a-z]|r(?:e
    [$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-mo-qs-z])|[$0-9_a-df-z])|i(?:n(?:d(?:o(?:w[$0-9_a-z]|[$0-9_a-vx-z])|
    [$0-9_a-np-z])|[$0-9_a-ce-z])|[$0-9_a-mo-z])|[$0-9_a-gj-z])|[_kqx-z]))[$0-9A-Z_a-z\x{80}-\x{10FFFF}]*|(?i-u:a
    (?:d(?:d)?|l(?:l|t(?:e(?:r)?)?)?|n(?:d)?|s|u(?:t(?:o(?:i(?:n(?:c(?:r(?:e(?:m(?:e(?:n(?:t)?)?)?)?)?)?)?)?)?)?)?
    )?|b(?:e(?:t(?:w(?:e(?:e(?:n)?)?)?)?)?)?|c(?:a(?:s(?:e)?)?|h(?:e(?:c(?:k)?)?)?|o(?:l(?:l(?:a(?:t(?:e)?)?)?)?|m
    (?:m(?:i(?:t)?)?)?|n(?:s(?:t(?:r(?:a(?:i(?:n(?:t)?)?)?)?)?)?)?)?|r(?:e(?:a(?:t(?:e)?)?)?|o(?:s(?:s)?)?)?)?|d
    (?:e(?:f(?:a(?:u(?:l(?:t)?)?)?|e(?:r(?:r(?:a(?:b(?:l(?:e)?)?)?)?)?)?)?|l(?:e(?:t(?:e)?)?)?)?|i(?:s(?:t(?:i(?:n
    (?:c(?:t)?)?)?)?)?)?|r(?:o(?:p)?)?)?|e(?:l(?:s(?:e)?)?|s(?:c(?:a(?:p(?:e)?)?)?)?|x(?:c(?:e(?:p(?:t)?)?)?|i(?:s
    (?:t(?:s)?)?)?)?)?|f(?:o(?:r(?:e(?:i(?:g(?:n)?)?)?)?)?|r(?:o(?:m)?)?|u(?:l(?:l)?)?)?|g(?:l(?:o(?:b)?)?|r(?:o
    (?:u(?:p(?:s)?)?)?)?)?|h(?:a(?:v(?:i(?:n(?:g)?)?)?)?)?|i(?:n(?:d(?:e(?:x(?:e(?:d)?)?)?)?|n(?:e(?:r)?)?|s(?:e
    (?:r(?:t)?)?)?|t(?:e(?:r(?:s(?:e(?:c(?:t)?)?)?)?)?|o)?)?|s(?:n(?:u(?:l(?:l)?)?)?)?)?|j(?:o(?:i(?:n)?)?)?|l(?:e
    (?:f(?:t)?)?|i(?:k(?:e)?|m(?:i(?:t)?)?)?)?|m(?:a(?:t(?:c(?:h)?)?)?)?|n(?:a(?:t(?:u(?:r(?:a(?:l)?)?)?)?)?|o(?:t
    (?:h(?:i(?:n(?:g)?)?)?|n(?:u(?:l(?:l)?)?)?)?)?|u(?:l(?:l)?)?)?|o(?:n|r(?:d(?:e(?:r)?)?)?|u(?:t(?:e(?:r)?)?)?)?
    |p(?:a(?:r(?:t(?:i(?:t(?:i(?:o(?:n)?)?)?)?)?)?)?|r(?:i(?:m(?:a(?:r(?:y)?)?)?)?)?)?|r(?:a(?:n(?:g(?:e)?)?)?|e
    (?:f(?:e(?:r(?:e(?:n(?:c(?:e(?:s)?)?)?)?)?)?)?|g(?:e(?:x(?:p)?)?)?|t(?:u(?:r(?:n(?:i(?:n(?:g)?)?)?)?)?)?)?|i
    (?:g(?:h(?:t)?)?)?|o(?:w(?:s)?)?)?|s(?:e(?:l(?:e(?:c(?:t)?)?)?|t)?)?|t(?:a(?:b(?:l(?:e)?)?)?|h(?:e(?:n)?)?|o|r
    (?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o(?:n)?)?)?)?)?)?)?)?)?)?|u(?:n(?:i(?:o(?:n)?|q(?:u(?:e)?)?)?)?|p(?:d(?:a(?:t
    (?:e)?)?)?)?|s(?:i(?:n(?:g)?)?)?)?|v(?:a(?:l(?:u(?:e(?:s)?)?)?)?)?|w(?:h(?:e(?:n|r(?:e)?)?)?|i(?:n(?:d(?:o(?:w
    )?)?)?)?)?)[\x{80}-\x{10FFFF}][$0-9A-Z_a-z\x{80}-\x{10FFFF}]*|(?i-u:a(?:d|l(?:t(?:e)?)?|n|u(?:t(?:o(?:i(?:n(?:
    c(?:r(?:e(?:m(?:e(?:n)?)?)?)?)?)?)?)?)?)?)?|b(?:e(?:t(?:w(?:e(?:e)?)?)?)?)?|c(?:a(?:s)?|h(?:e(?:c)?)?|o(?:l(?:
    l(?:a(?:t)?)?)?|m(?:m(?:i)?)?|n(?:s(?:t(?:r(?:a(?:i(?:n)?)?)?)?)?)?)?|r(?:e(?:a(?:t)?)?|o(?:s)?)?)?|d(?:e(?:f
    (?:a(?:u(?:l)?)?|e(?:r(?:r(?:a(?:b(?:l)?)?)?)?)?)?|l(?:e(?:t)?)?)?|i(?:s(?:t(?:i(?:n(?:c)?)?)?)?)?|r(?:o)?)?|e
    (?:l(?:s)?|s(?:c(?:a(?:p)?)?)?|x(?:c(?:e(?:p)?)?|i(?:s(?:t)?)?)?)?|f(?:o(?:r(?:e(?:i(?:g)?)?)?)?|r(?:o)?|u(?:l
    )?)?|g(?:l(?:o)?|r(?:o(?:u)?)?)?|h(?:a(?:v(?:i(?:n)?)?)?)?|i(?:n(?:d(?:e(?:x(?:e))?)?|n(?:e)?|s(?:e(?:r)?)?|t
    (?:e(?:r(?:s(?:e(?:c)?)?)?)?)?)|s(?:n(?:u(?:l)?)?))?|j(?:o(?:i)?)?|l(?:e(?:f)?|i(?:k|m(?:i)?)?)?|m(?:a(?:t(?:c
    )?)?)?|n(?:a(?:t(?:u(?:r(?:a)?)?)?)?|o(?:t(?:h(?:i(?:n)?)?|n(?:u(?:l)?)?))?|u(?:l)?)?|o(?:r(?:d(?:e)?)|u(?:t
    (?:e)?)?)?|p(?:a(?:r(?:t(?:i(?:t(?:i(?:o)?)?)?)?)?)?|r(?:i(?:m(?:a(?:r)?)?)?)?)?|r(?:a(?:n(?:g)?)?|e(?:f(?:e
    (?:r(?:e(?:n(?:c(?:e)?)?)?)?)?)?|g(?:e(?:x)?)?|t(?:u(?:r(?:n(?:i(?:n)?)?)?)?)?)?|i(?:g(?:h)?)?|o(?:w)?)?|s(?:e
    (?:l(?:e(?:c)?)?)?)?|t(?:a(?:b(?:l)?)?|h(?:e)?|r(?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o)?)?)?)?)?)?)?)?)?|u(?:n(?:i
    (?:o|q(?:u)?)?)?|p(?:d(?:a(?:t)?)?)?|s(?:i(?:n)?)?)?|v(?:a(?:l(?:u(?:e)?)?)?)?|w(?:h(?:e(?:r)?)?|i(?:n(?:d(?:o
    )?)?)?)?)(?-u:\b)|[\x{80}-\x{10FFFF}][$0-9A-Z_a-z\x{80}-\x{10FFFF}]*
            | (?i-u:like|glob|regexp|match|window|indexed|cross|full|inner|left|natural|outer|right)(?-u:\b)
            | "(?:[^"]|"")*" | \[[^\]]*\] | `(?:[^`]|``)*` | '(?:[^']|'')*'
            "#
            ; |found, _| found.map(name)
        )?
        _1 = (
            r"(?i-u)partition\b" r"(?i-u)by\b" (Expr ; list ; push) "," +
            ; |found, _| found.map(|(_, _, list)| list)
        )?
        _2 = (
            r"(?i-u)order\b" r"(?i-u)by\b" (SortedColumn ; list ; push) "," +
            ; |found, _| found.map(|(_, _, list)| list)
        )?
        _3 = (FrameClause ; |found, _| found)?
        ")"
    )]
    pub struct Window<'a>(
        pub Option<Name<'a>>,
        pub Option<BVec<'a, Expr<'a>>>,
        pub Option<BVec<'a, SortedColumn<'a>>>,
        pub Option<FrameClause<'a>>,
    );

    /// `frame_opt`: the mode, the bounds, `frame_exclude_opt`.
    #[parse(
        _0 = (FrameMode) _1 = (FrameExtent)
        _2 = (r"(?i-u)exclude\b" FrameExclude ; |found, _| found.map(|(_, value)| value))?
    )]
    pub struct FrameClause<'a>(pub FrameMode, pub FrameExtent<'a>, pub Option<FrameExclude>);

    /// The bounds of `frame_opt`, the start never after the end, as `sqlite3WindowAlloc` rejects that.
    pub enum FrameExtent<'a> {
        /// `frame_bound_s` alone, never `expr FOLLOWING`, as the end is then `CURRENT ROW`.
        #[parse(_0 = (FrameBound@{Earliest, Current, Preceding}))]
        Start(FrameBound<'a>),
        /// `BETWEEN UNBOUNDED PRECEDING AND frame_bound_e`, `BETWEEN expr PRECEDING AND frame_bound_e`.
        #[parse(
            r"(?i-u)between\b" _0 = (FrameBound@{Earliest, Preceding}) r"(?i-u)and\b"
            _1 = (FrameBound@{Latest, Current, Preceding, Following})
        )]
        Between(FrameBound<'a>, FrameBound<'a>),
        /// `BETWEEN CURRENT ROW AND …`: the end, `CURRENT ROW`, `expr FOLLOWING` or `UNBOUNDED FOLLOWING`.
        #[parse(
            r"(?i-u)between\b" r"(?i-u)current\b" r"(?i-u)row\b" r"(?i-u)and\b"
            _0 = (FrameBound@{Latest, Current, Following})
        )]
        Current(FrameBound<'a>),
        /// `BETWEEN expr FOLLOWING AND …`: the offset, then the end, `expr FOLLOWING` or `UNBOUNDED FOLLOWING`.
        #[parse(
            r"(?i-u)between\b" _0 = (Expr ; arena) r"(?i-u)following\b" r"(?i-u)and\b"
            _1 = (FrameBound@{Latest, Following})
        )]
        Following(&'a Expr<'a>, FrameBound<'a>),
    }

    /// `frame_bound_s`, `frame_bound_e`.
    pub enum FrameBound<'a> {
        /// `UNBOUNDED PRECEDING`.
        #[parse(r"(?i-u)unbounded\b" r"(?i-u)preceding\b")]
        Earliest,
        /// `UNBOUNDED FOLLOWING`.
        #[parse(r"(?i-u)unbounded\b" r"(?i-u)following\b")]
        Latest,
        /// `CURRENT ROW`.
        #[parse(r"(?i-u)current\b" r"(?i-u)row\b")]
        Current,
        #[parse(_0 = (Expr ; arena) r"(?i-u)preceding\b")]
        Preceding(&'a Expr<'a>),
        #[parse(_0 = (Expr ; arena) r"(?i-u)following\b")]
        Following(&'a Expr<'a>),
    }

    /// `filter_over`: `filter_clause` with maybe `over_clause`, or `over_clause` alone.
    pub enum FunctionTail<'a> {
        /// `filter_clause`, then maybe `over_clause`.
        #[parse(r"(?i-u)filter\b" "(" r"(?i-u)where\b" _0 = (Expr ; arena) ")" _1 = (Over ; |found, _| found)?)]
        Filter(&'a Expr<'a>, Option<Over<'a>>),
        /// `over_clause` alone.
        #[parse(_0 = (Over))]
        Window(Over<'a>),
    }

    /// `over_clause`.
    pub enum Over<'a> {
        /// `OVER LP window RP`.
        #[parse(r"(?i-u)over\b" _0 = (Window))]
        Window(Window<'a>),
        /// `OVER nm`.
        #[parse(r"(?i-u)over\b" _0 = (Name))]
        Name(Name<'a>),
    }

    /// `expr`, one variant per `parse.y` operator: an operand is the group of variants binding as tight or tighter,
    /// plus `Not`, which Lemon shifts there and whose operand takes every tighter operator. Each group holds a
    /// variant starting with itself, so peggen grows it; `Not` follows the operators and each operator is one regex,
    /// so peggen skips calls to tighter groups.
    pub enum Expr<'a> {
        /// `expr OR expr`.
        #[parse(
            _0 = (Expr ; arena) r"(?i-u)or\b"
            _1 = (
                Expr@{
                    And, Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum,
                    Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Or(&'a Expr<'a>, &'a Expr<'a>),
        /// `expr AND expr`.
        #[parse(
            _0 = (
                Expr@{
                    And, Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum,
                    Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?i-u)and\b"
            _1 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        And(&'a Expr<'a>, &'a Expr<'a>),
        /// `expr EQ|NE expr`, `expr IS [NOT] [DISTINCT FROM] expr`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (
                r"(?x)
                (?i-u:is)(?-u:\b)
                (?:
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                    (?i-u:not)(?-u:\b)
                )?
                (?:
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                    (?i-u:distinct)(?-u:\b)
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                    (?i-u:from)(?-u:\b)
                )?
                | ==? | != | <>
                "
                ; operator
            )
            _2 = (
                Expr@{
                    Compare, Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists,
                    Raise, Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Equality(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr likeop expr [ESCAPE expr]`: the left side, `NOT`, the operator, the pattern, the escape.
        #[parse(
            (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?x)
                (?:
                    (?i-u:not)(?-u:\b)
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                )?
                (?i-u:like|glob|regexp|match)(?-u:\b)
            "
            (
                Expr@{
                    Compare, Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists,
                    Raise, Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            (
                r"(?i-u)escape\b"
                Expr@{
                    Compare, Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists,
                    Raise, Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                }
                ; |found, bump| found.map(|(_, value)| arena(value, bump))
            )?
            |left, text, pattern, escape, _| {
                let (flip, kind) = likeop(text);
                (left, flip, kind, pattern, escape)
            }
        )]
        Like(&'a Expr<'a>, bool, LikeOperator, &'a Expr<'a>, Option<&'a Expr<'a>>),
        /// `expr between_op expr AND expr`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"(?i-u)not\b" ; flag)? r"(?i-u)between\b"
            _2 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?i-u)and\b"
            _3 = (
                Expr@{
                    Compare, Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists,
                    Raise, Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Between(&'a Expr<'a>, bool, &'a Expr<'a>, &'a Expr<'a>),
        /// `expr in_op LP select RP`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"(?i-u)not\b" ; flag)? r"(?i-u)in\b" "(" _2 = (Select ; arena) ")"
        )]
        Inselect(&'a Expr<'a>, bool, &'a Select<'a>),
        /// `expr in_op LP exprlist RP`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"(?i-u)not\b" ; flag)? r"(?i-u)in\b" "(" _2 = (Expr ; list ; push) "," * ")"
        )]
        Inlist(&'a Expr<'a>, bool, BVec<'a, Expr<'a>>),
        /// `expr in_op nm dbnm paren_exprlist`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"(?i-u)not\b" ; flag)? r"(?i-u)in\b" _2 = (QualifiedName)
            _3 = ("(" (Expr ; list ; push) "," * ")" ; |found, _| found)?
        )]
        Intable(&'a Expr<'a>, bool, QualifiedName<'a>, Option<BVec<'a, Expr<'a>>>),
        /// `expr ISNULL`.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?i-u)isnull\b"
        )]
        Isnull(&'a Expr<'a>),
        /// `expr NOTNULL`, `expr NOT NULL`: one regex, as `NOTNULL` is `NOT NULL` with no space between.
        #[parse(
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?i-u:not)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/)*(?i-u:null)(?-u:\b)"
        )]
        Notnull(&'a Expr<'a>),
        /// `expr LT|GT|GE|LE expr`.
        #[parse(
            _0 = (
                Expr@{
                    Compare, Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists,
                    Raise, Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"<=|>=|<|>" ; operator)
            _2 = (
                Expr@{
                    Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise,
                    Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Compare(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr BITAND|BITOR|LSHIFT|RSHIFT expr`.
        #[parse(
            _0 = (
                Expr@{
                    Bitwise, Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise,
                    Subquery, Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"<<|>>|&|\|" ; operator)
            _2 = (
                Expr@{
                    Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Bitwise(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr PLUS|MINUS expr`.
        #[parse(
            _0 = (
                Expr@{
                    Sum, Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"\+|-" ; operator)
            _2 = (
                Expr@{
                    Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Sum(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr STAR|SLASH|REM expr`.
        #[parse(
            _0 = (
                Expr@{
                    Product, Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery,
                    Parens, Star, Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"\*|/|%" ; operator)
            _2 = (
                Expr@{
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Product(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr CONCAT expr`, `expr PTR expr`.
        #[parse(
            _0 = (
                Expr@{
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
            _1 = (r"\|\||->>|->" ; operator)
            _2 = (
                Expr@{
                    Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star, Distinct,
                    Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Concat(&'a Expr<'a>, Operator, &'a Expr<'a>),
        /// `expr COLLATE ids`.
        #[parse(
            _0 = (
                Expr@{
                    Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star, Distinct,
                    Call, Doubly, Qualified, Id
                } ; arena
            )
            r"(?i-u)collate\b" _1 = (Name@{Word, Like, Window, Quoted, Text})
        )]
        Collate(&'a Expr<'a>, Name<'a>),
        /// `NOT expr`.
        #[parse(
            r"(?i-u)not\b"
            _0 = (
                Expr@{
                    Equality, Like, Between, Inselect, Inlist, Intable, Isnull, Notnull, Compare, Bitwise, Sum, Product,
                    Concat, Collate, Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star,
                    Distinct, Call, Doubly, Qualified, Id
                } ; arena
            )
        )]
        Not(&'a Expr<'a>),
        /// `BITNOT expr`, `PLUS expr`, `MINUS expr`.
        #[parse(
            _0 = (UnaryOperator)
            _1 = (
                Expr@{
                    Not, Unary, Literal, Variable, Cast, Case, Exists, Raise, Subquery, Parens, Star, Distinct, Call,
                    Doubly, Qualified, Id
                } ; arena
            )
        )]
        Unary(UnaryOperator, &'a Expr<'a>),
        /// `term`, before the names, as Lemon shifts `CTIME_KW` as the keyword where an expression starts.
        #[parse(_0 = (Literal))]
        Literal(Literal<'a>),
        /// `VARIABLE`: `?`, `?N` with N from 1 to 32766, or `:`, `@`, `$`, `#` before a name; never `#N`, which
        /// `parse.y` rejects, nor another `?N`, which `sqlite3ExprAssignVarNumber` rejects.
        #[parse(
            _0 = (
                r"(?x)
                \?(?:0*(?:3276[0-6]|327[0-5][0-9]|32[0-6][0-9]{2}|3[01][0-9]{3}|[12][0-9]{4}|[1-9][0-9]{0,3}))?
                | [$@:](?:::)*[$0-9A-Z_a-z\x{80}-\x{10FFFF}](?:[$0-9A-Z_a-z\x{80}-\x{10FFFF}]|::)*
                  (?:\([^\t\n\x0B\x0C\r\x20)]*\))?
                | \#(?:[$A-Z_a-z\x{80}-\x{10FFFF}]|(?:::)+[$0-9A-Z_a-z\x{80}-\x{10FFFF}])
                  (?:[$0-9A-Z_a-z\x{80}-\x{10FFFF}]|::)*
                  (?:\([^\t\n\x0B\x0C\r\x20)]*\))?
                "
            )
        )]
        Variable(&'a str),
        /// `CAST LP expr AS typetoken RP`; `CAST` commits, as Lemon shifts it as the keyword.
        #[parse(
            r"(?i-u)cast\b" % "(" _0 = (Expr ; arena) r"(?i-u)as\b" _1 = (Type ; |found, _| found)? ")"
        )]
        Cast(&'a Expr<'a>, Option<Type<'a>>),
        /// `CASE case_operand case_exprlist case_else END`.
        #[parse(
            r"(?i-u)case\b" _0 = (Expr ; |found, bump| found.map(|value| arena(value, bump)))?
            _1 = (
                r"(?i-u)when\b" Expr r"(?i-u)then\b" Expr
                ; list ; |list, _, cond, _, value, _| list.push((cond, value))
            )+
            _2 = (r"(?i-u)else\b" Expr ; |found, bump| found.map(|(_, value)| arena(value, bump)))? r"(?i-u)end\b"
        )]
        Case(Option<&'a Expr<'a>>, BVec<'a, (Expr<'a>, Expr<'a>)>, Option<&'a Expr<'a>>),
        /// `EXISTS LP select RP`.
        #[parse(r"(?i-u)exists\b" "(" _0 = (Select ; arena) ")")]
        Exists(&'a Select<'a>),
        /// `RAISE LP IGNORE RP`, `RAISE LP raisetype COMMA expr RP`; `RAISE` commits, as Lemon shifts it as the
        /// keyword.
        #[parse(
            r"(?i-u)raise\b" % "(" _0 = (ResolveType@{Rollback, Abort, Fail, Ignore})
            _1 = ("," Expr ; |found, bump| found.map(|value| arena(value, bump)))? ")"
        )]
        Raise(ResolveType, Option<&'a Expr<'a>>),
        /// `LP select RP`.
        #[parse("(" _0 = (Select ; arena) ")")]
        Subquery(&'a Select<'a>),
        /// `LP expr RP`, `LP nexprlist COMMA expr RP`.
        #[parse("(" _0 = (Expr ; list ; push) "," + ")")]
        Parens(BVec<'a, Expr<'a>>),
        /// `idj LP STAR RP [filter_over]`.
        #[parse(
            _0 = (Name@{Word, Like, Window, Quoted, Join, Indexed}) "(" "*" ")" _1 = (FunctionTail ; |found, _| found)?
        )]
        Star(Name<'a>, Option<FunctionTail<'a>>),
        /// `idj LP DISTINCT exprlist [ORDER BY sortlist] RP [filter_clause]`: never `over_clause`, as
        /// `sqlite3WindowAttach` rejects `DISTINCT` there.
        #[parse(
            _0 = (Name@{Word, Like, Window, Quoted, Join, Indexed}) "(" r"(?i-u)distinct\b"
            _1 = (Expr ; list ; push) "," *
            _2 = (
                r"(?i-u)order\b" r"(?i-u)by\b" (SortedColumn ; list ; push) "," +
                ; |found, _| found.map(|(_, _, list)| list)
            )?
            ")"
            _3 = (
                r"(?i-u)filter\b" "(" r"(?i-u)where\b" Expr ")"
                ; |found, bump| found.map(|(_, _, value)| arena(value, bump))
            )?
        )]
        Distinct(Name<'a>, BVec<'a, Expr<'a>>, Option<BVec<'a, SortedColumn<'a>>>, Option<&'a Expr<'a>>),
        /// `idj LP [ALL] exprlist [ORDER BY sortlist] RP [filter_over]`: whether `ALL`.
        #[parse(
            _0 = (Name@{Word, Like, Window, Quoted, Join, Indexed}) "(" _1 = (r"(?i-u)all\b" ; flag)?
            _2 = (Expr ; list ; push) "," *
            _3 = (
                r"(?i-u)order\b" r"(?i-u)by\b" (SortedColumn ; list ; push) "," +
                ; |found, _| found.map(|(_, _, list)| list)
            )?
            ")" _4 = (FunctionTail ; |found, _| found)?
        )]
        Call(Name<'a>, bool, BVec<'a, Expr<'a>>, Option<BVec<'a, SortedColumn<'a>>>, Option<FunctionTail<'a>>),
        /// `nm DOT nm DOT nm`.
        #[parse(_0 = (Name) "." _1 = (Name) "." _2 = (Name))]
        Doubly(Name<'a>, Name<'a>, Name<'a>),
        /// `nm DOT nm`.
        #[parse(_0 = (Name) "." _1 = (Name))]
        Qualified(Name<'a>, Name<'a>),
        /// `idj`.
        #[parse(_0 = (Name@{Word, Like, Window, Quoted, Join, Indexed}))]
        Id(Name<'a>),
    }

    /// `term`.
    pub enum Literal<'a> {
        /// `INTEGER`, `FLOAT`, `QNUMBER`: `_` only between two digits, as `sqlite3DequoteNumber` rejects it elsewhere.
        #[parse(
            _0 = (
                r"(?x)
                0[xX][0-9A-Fa-f](?:_?[0-9A-Fa-f])*(?-u:\b)
                | [0-9](?:_?[0-9])*\.[0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                | [0-9](?:_?[0-9])*\.(?:[eE][+-]?[0-9](?:_?[0-9])*(?-u:\b)|(?-u:\B))
                | [0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                | \.[0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                "
            )
        )]
        Number(&'a str),
        /// `STRING`.
        #[parse(_0 = (r"'(?:[^']|'')*'"))]
        Text(&'a str),
        /// `BLOB`.
        #[parse(_0 = (r"[xX]'(?:[0-9A-Fa-f]{2})*'"))]
        Blob(&'a str),
        /// `NULL`.
        #[parse(r"(?i-u)null\b")]
        Null,
        /// `CTIME_KW`.
        #[parse(_0 = (r"(?i-u)current_(?:timestamp|time|date)\b"))]
        Clock(&'a str),
    }

    /// `with insert_cmd INTO xfullname idlist_opt …`.
    #[parse(
        with = (With ; |found, _| found)?
        mode = (
            r"(?x)
                (?i-u:insert)(?-u:\b)
                (?:
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                    (?i-u:or)(?-u:\b)
                    (?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*
                    (?i-u:rollback|abort|fail|ignore|replace)(?-u:\b)
                )?
                | (?i-u:replace)(?-u:\b)
            "
            ; resolve
        )
        r"(?i-u)into\b" name = (AliasedName)
        cols = ("(" (Name ; list ; push) "," + ")" ; |found, _| found)? body = (InsertBody)
    )]
    pub struct Insert<'a> {
        /// `with`.
        pub with: Option<With<'a>>,
        /// `orconf` after `INSERT`; `Replace` for `REPLACE`.
        pub mode: Option<ResolveType>,
        /// `xfullname`.
        pub name: AliasedName<'a>,
        /// `idlist_opt`.
        pub cols: Option<BVec<'a, Name<'a>>>,
        /// What is inserted.
        pub body: InsertBody<'a>,
    }

    /// What `INSERT` inserts.
    pub enum InsertBody<'a> {
        /// `select upsert`.
        #[parse(_0 = (Select) _1 = (Upsert ; |found, _| found)?)]
        Select(Select<'a>, Option<Upsert<'a>>),
        /// `DEFAULT VALUES returning`.
        #[parse(
            r"(?i-u)default\b" r"(?i-u)values\b"
            _0 = (
                r"(?i-u)returning\b" (ResultColumn ; list ; push) "," +
                ; |found, _| found.map(|(_, list)| list)
            )?
        )]
        Default(Option<BVec<'a, ResultColumn<'a>>>),
    }

    /// `upsert`, never empty: a caller that matches nothing here takes `None`.
    pub enum Upsert<'a> {
        /// `ON CONFLICT` clauses with a target, maybe one without last; then `RETURNING`.
        #[parse(
            (
                r"(?i-u)on\b" r"(?i-u)conflict\b" "(" (SortedColumn ; list ; push) "," + ")"
                (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))? UpsertDo
                ; list ; |list, _, _, cols, cond, act, _| list.push(UpsertClause(Some((cols, cond)), act))
            ) +
            (
                r"(?i-u)on\b" r"(?i-u)conflict\b" UpsertDo
                ; |found, _| found.map(|(_, _, act)| UpsertClause(None, act))
            )?
            (r"(?i-u)returning\b" (ResultColumn ; list ; push) "," + ; |found, _| found.map(|(_, list)| list))?
            |mut list: BVec<'a, UpsertClause<'a>>, last, rets, _| {
                list.extend(last);
                (list, rets)
            }
        )]
        Targeted(BVec<'a, UpsertClause<'a>>, Option<BVec<'a, ResultColumn<'a>>>),
        /// `ON CONFLICT` without a target, then what to do; then `RETURNING`.
        #[parse(
            r"(?i-u)on\b" r"(?i-u)conflict\b" _0 = (UpsertDo)
            _1 = (r"(?i-u)returning\b" (ResultColumn ; list ; push) "," + ; |found, _| found.map(|(_, list)| list))?
        )]
        Fallback(UpsertDo<'a>, Option<BVec<'a, ResultColumn<'a>>>),
        /// `RETURNING` alone.
        #[parse(r"(?i-u)returning\b" _0 = (ResultColumn ; list ; push) "," +)]
        Returned(BVec<'a, ResultColumn<'a>>),
    }

    /// One `ON CONFLICT` clause: the target's columns and `where_opt`, then what to do.
    #[parse(
        r"(?i-u)on\b" r"(?i-u)conflict\b"
        _0 = (
            "(" (SortedColumn ; list ; push) "," + ")"
            (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
            ; |found, _| found
        )?
        _1 = (UpsertDo)
    )]
    pub struct UpsertClause<'a>(pub Option<(BVec<'a, SortedColumn<'a>>, Option<Expr<'a>>)>, pub UpsertDo<'a>);

    /// `DO NOTHING`, `DO UPDATE SET setlist where_opt`.
    pub enum UpsertDo<'a> {
        #[parse(r"(?i-u)do\b" r"(?i-u)nothing\b")]
        Nothing,
        #[parse(
            r"(?i-u)do\b" r"(?i-u)update\b" r"(?i-u)set\b" _0 = (Set ; list ; push) "," +
            _1 = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        )]
        Update(BVec<'a, Set<'a>>, Option<Expr<'a>>),
    }

    /// `with UPDATE orconf xfullname indexed_opt SET setlist from where_opt_ret`: `parse.y` rejects `ORDER BY` and
    /// `LIMIT` without `SQLITE_ENABLE_UPDATE_DELETE_LIMIT`.
    #[parse(
        with = (With ; |found, _| found)? r"(?i-u)update\b"
        mode = (r"(?i-u)or\b" ResolveType ; |found, _| found.map(|(_, value)| value))?
        name = (AliasedName) hint = (Indexed ; |found, _| found)?
        r"(?i-u)set\b" sets = (Set ; list ; push) "," +
        from = (r"(?i-u)from\b" FromClause ; |found, _| found.map(|(_, value)| value))?
        cond = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        rets = (
            r"(?i-u)returning\b" (ResultColumn ; list ; push) "," + ; |found, _| found.map(|(_, list)| list)
        )?
    )]
    pub struct Update<'a> {
        /// `with`.
        pub with: Option<With<'a>>,
        /// `orconf`.
        pub mode: Option<ResolveType>,
        /// `xfullname`.
        pub name: AliasedName<'a>,
        /// `indexed_opt`.
        pub hint: Option<Indexed<'a>>,
        /// `setlist`.
        pub sets: BVec<'a, Set<'a>>,
        /// `from`.
        pub from: Option<FromClause<'a>>,
        /// `WHERE` of `where_opt_ret`.
        pub cond: Option<Expr<'a>>,
        /// `RETURNING` of `where_opt_ret`.
        pub rets: Option<BVec<'a, ResultColumn<'a>>>,
    }

    /// `with DELETE FROM xfullname indexed_opt where_opt_ret`: `parse.y` rejects `ORDER BY` and `LIMIT` without
    /// `SQLITE_ENABLE_UPDATE_DELETE_LIMIT`.
    #[parse(
        with = (With ; |found, _| found)? r"(?i-u)delete\b" r"(?i-u)from\b" name = (AliasedName)
        hint = (Indexed ; |found, _| found)? cond = (r"(?i-u)where\b" Expr ; |found, _| found.map(|(_, value)| value))?
        rets = (
            r"(?i-u)returning\b" (ResultColumn ; list ; push) "," + ; |found, _| found.map(|(_, list)| list)
        )?
    )]
    pub struct Delete<'a> {
        /// `with`.
        pub with: Option<With<'a>>,
        /// `xfullname`.
        pub name: AliasedName<'a>,
        /// `indexed_opt`.
        pub hint: Option<Indexed<'a>>,
        /// `WHERE` of `where_opt_ret`.
        pub cond: Option<Expr<'a>>,
        /// `RETURNING` of `where_opt_ret`.
        pub rets: Option<BVec<'a, ResultColumn<'a>>>,
    }

    /// A `setlist` item.
    pub enum Set<'a> {
        /// `nm EQ expr`.
        #[parse(_0 = (Name) r"==?" _1 = (Expr))]
        One(Name<'a>, Expr<'a>),
        /// `LP idlist RP EQ expr`.
        #[parse("(" _0 = (Name ; list ; push) "," + ")" r"==?" _1 = (Expr))]
        Many(BVec<'a, Name<'a>>, Expr<'a>),
    }

    /// `xfullname`: the name, the alias after `AS`.
    #[parse(_0 = (QualifiedName) _1 = (r"(?i-u)as\b" Name ; |found, _| found.map(|(_, value)| value))?)]
    pub struct AliasedName<'a>(pub QualifiedName<'a>, pub Option<Name<'a>>);

    /// `fullname`, `nm dbnm`: the schema, the name.
    #[parse(
        Name ("." Name ; |found, _| found)?
        |first, rest, _| match rest {
            Some(name) => (Some(first), name),
            None => (None, first),
        }
    )]
    pub struct QualifiedName<'a>(pub Option<Name<'a>>, pub Name<'a>);

    /// The rules led by `ALTER TABLE fullname`.
    pub enum AlterTable<'a> {
        /// `RENAME kwcolumn_opt nm TO nm`.
        #[parse(r"(?i-u)rename\b" (r"(?i-u)column\b" ; flag)? _0 = (Name) r"(?i-u)to\b" _1 = (Name))]
        RenameColumn(Name<'a>, Name<'a>),
        /// `RENAME TO nm`.
        #[parse(r"(?i-u)rename\b" r"(?i-u)to\b" _0 = (Name))]
        RenameTable(Name<'a>),
        /// `ADD [CONSTRAINT nm] CHECK LP expr RP onconf`.
        #[parse(
            r"(?i-u)add\b" _0 = (r"(?i-u)constraint\b" Name ; |found, _| found.map(|(_, value)| value))?
            r"(?i-u)check\b" "(" _1 = (Expr) ")"
            _2 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        AddCheck(Option<Name<'a>>, Expr<'a>, Option<ResolveType>),
        /// `ADD kwcolumn_opt nm typetoken carglist`.
        #[parse(r"(?i-u)add\b" (r"(?i-u)column\b" ; flag)? _0 = (ColumnDefinition))]
        AddColumn(ColumnDefinition<'a>),
        /// `DROP CONSTRAINT nm`.
        #[parse(r"(?i-u)drop\b" r"(?i-u)constraint\b" _0 = (Name))]
        DropConstraint(Name<'a>),
        /// `DROP kwcolumn_opt nm`.
        #[parse(r"(?i-u)drop\b" (r"(?i-u)column\b" ; flag)? _0 = (Name))]
        DropColumn(Name<'a>),
        /// `ALTER kwcolumn_opt nm DROP NOT NULL`.
        #[parse(
            r"(?i-u)alter\b" (r"(?i-u)column\b" ; flag)? _0 = (Name) r"(?i-u)drop\b" r"(?i-u)not\b" r"(?i-u)null\b"
        )]
        DropNotnull(Name<'a>),
        /// `ALTER kwcolumn_opt nm SET NOT NULL onconf`.
        #[parse(
            r"(?i-u)alter\b" (r"(?i-u)column\b" ; flag)? _0 = (Name) r"(?i-u)set\b" r"(?i-u)not\b" r"(?i-u)null\b"
            _1 = (r"(?i-u)on\b" r"(?i-u)conflict\b" ResolveType ; |found, _| found.map(|(_, _, value)| value))?
        )]
        SetNotnull(Name<'a>, Option<ResolveType>),
    }

    /// The value of `PRAGMA`.
    pub enum PragmaBody<'a> {
        /// `EQ nmnum`, `EQ minus_num`.
        #[parse(r"==?" _0 = (PragmaValue))]
        Equals(PragmaValue<'a>),
        /// `LP nmnum RP`, `LP minus_num RP`.
        #[parse("(" _0 = (PragmaValue) ")")]
        Call(PragmaValue<'a>),
    }

    /// `nmnum` and `minus_num`.
    pub enum PragmaValue<'a> {
        /// `plus_num`, `minus_num`.
        #[parse(_0 = (Signed))]
        Number(Signed<'a>),
        /// `nm`.
        #[parse(_0 = (Name))]
        Name(Name<'a>),
        /// `ON`, `DELETE`, `DEFAULT`.
        #[parse(_0 = (r"(?i-u)(?:on|delete|default)\b"))]
        Keyword(&'a str),
    }

    /// A `vtabargtoken`, or an item of `anylist`.
    pub enum ModuleToken<'a> {
        /// `ANY`: one token other than `(`, `)` and `,`.
        #[parse(
            _0 = (
                r#"(?x)
                '(?:[^']|'')*' | "(?:[^"]|"")*" | \[[^\]]*\] | `(?:[^`]|``)*` | [xX]'(?:[0-9A-Fa-f]{2})*'
                | 0[xX][0-9A-Fa-f](?:_?[0-9A-Fa-f])*(?-u:\b)
                | [0-9](?:_?[0-9])*\.[0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                | [0-9](?:_?[0-9])*\.(?:[eE][+-]?[0-9](?:_?[0-9])*(?-u:\b)|(?-u:\B))
                | [0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                | \.[0-9](?:_?[0-9])*(?:[eE][+-]?[0-9](?:_?[0-9])*)?(?-u:\b)
                | \?[0-9]*
                | [$@:\#](?:::)*[$0-9A-Z_a-z\x{80}-\x{10FFFF}](?:[$0-9A-Z_a-z\x{80}-\x{10FFFF}]|::)*
                  (?:\([^\t\n\x0B\x0C\r\x20)]*\))?
                | [A-Z_a-z\x{80}-\x{10FFFF}][$0-9A-Z_a-z\x{80}-\x{10FFFF}]*
                | ->> | -> | - | \|\| | \| | <= | <> | << | < | >= | >> | > | == | = | != | [+*/%&~;.]
                "#
            )
        )]
        Plain(&'a str),
        /// `,`, only inside parentheses.
        #[parse(",")]
        Comma,
        /// `lp anylist RP`, nested to any depth.
        #[parse("(" _0 = (ModuleToken ; list ; push) * ")")]
        Nested(BVec<'a, ModuleToken<'a>>),
    }

    /// A name, by its token. `nm` is every variant; `ids` is `Word`, `Like`, `Window`, `Quoted`, `Text`; `idj` is
    /// every variant except `Text`.
    pub enum Name<'a> {
        /// `ID`: a word that is no keyword SQLite reserves, `JOIN_KW`, `INDEXED`, `WINDOW`, `LIKE_KW` or `MATCH`;
        /// `sqlident.py word` prints its regex.
        #[parse(
            _0 = (
                r"(?x)
    (?i-u:(?:a(?:d(?:d[$0-9_a-z]|[$0-9_a-ce-z])|l(?:l[$0-9_a-z]|t(?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|
    [$0-9_a-km-su-z])|n(?:d[$0-9_a-z]|[$0-9_a-ce-z])|s[$0-9_a-z]|u(?:t(?:o(?:i(?:n(?:c(?:r(?:e(?:m(?:e(?:n(?:t
    [$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-mo-z])|[$0-9_a-df-z])|[$0-9_a-ln-z])|[$0-9_a-df-z])|[$0-9_a-qs-z])|
    [$0-9_a-bd-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-np-z])|[$0-9_a-su-z])|[$0-9_a-ce-kmo-rtv-z])|b(?:e(?:t(?:
    w(?:e(?:e(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-df-z])|[$0-9_a-df-z])|[$0-9_a-vx-z])|[$0-9_a-su-z])|
    [$0-9_a-df-z])|c(?:a(?:s(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-rt-z])|h(?:e(?:c(?:k[$0-9_a-z]|[$0-9_a-jl-z])|
    [$0-9_a-bd-z])|[$0-9_a-df-z])|o(?:l(?:l(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_b-z])|
    [$0-9_a-km-z])|m(?:m(?:i(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-hj-z])|[$0-9_a-ln-z])|n(?:s(?:t(?:r(?:a(?:i(?:n
    (?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-su-z])|
    [$0-9_a-rt-z])|[$0-9_a-ko-z])|r(?:e(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_b-z])|o(?:s(?:s
    [$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-rt-z])|[$0-9_a-df-np-z])|[$0-9_b-gi-np-qs-z])|d(?:e(?:f(?:a(?:u(?:l(?:t
    [$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-km-z])|[$0-9_a-tv-z])|e(?:r(?:r(?:a(?:b(?:l(?:e[$0-9_a-z]|[$0-9_a-df-z])|
    [$0-9_a-km-z])|[$0-9_ac-z])|[$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-qs-z])|[$0-9_b-df-z])|l(?:e(?:t(?:e[$0-9_a-z]|
    [$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_a-df-z])|[$0-9_a-eg-km-z])|i(?:s(?:t(?:i(?:n(?:c(?:t[$0-9_a-z]|
    [$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-su-z])|[$0-9_a-rt-z])|r(?:o(?:p[$0-9_a-z]|
    [$0-9_a-oq-z])|[$0-9_a-np-z])|[$0-9_a-df-hj-qs-z])|e(?:l(?:s(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-rt-z])|s(?:c
    (?:a(?:p(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-oq-z])|[$0-9_b-z])|[$0-9_a-bd-z])|x(?:c(?:e(?:p(?:t[$0-9_a-z]|
    [$0-9_a-su-z])|[$0-9_a-oq-z])|[$0-9_a-df-z])|i(?:s(?:t(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-su-z])|
    [$0-9_a-rt-z])|[$0-9_a-bd-hj-z])|[$0-9_a-km-rt-wy-z])|f(?:o(?:r(?:e(?:i(?:g(?:n[$0-9_a-z]|[$0-9_a-mo-z])|
    [$0-9_a-fh-z])|[$0-9_a-hj-z])|[$0-9_a-df-z])|[$0-9_a-qs-z])|r(?:o(?:m[$0-9_a-z]|[$0-9_a-ln-z])|[$0-9_a-np-z])|
    u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|[$0-9_a-np-qs-tv-z])|g(?:l(?:o(?:b[$0-9_a-z]|[$0-9_ac-z])|
    [$0-9_a-np-z])|r(?:o(?:u(?:p[$0-9_a-z]|[$0-9_a-oq-z])|[$0-9_a-tv-z])|[$0-9_a-np-z])|[$0-9_a-km-qs-z])|h(?:a(?:
    v(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-uw-z])|[$0-9_b-z])|i(?:n(?:d(?:e
    (?:x(?:e(?:d[$0-9_a-z]|[$0-9_a-ce-z])|[$0-9_a-df-z])|[$0-9_a-wy-z])|[$0-9_a-df-z])|n(?:e(?:r[$0-9_a-z]|
    [$0-9_a-qs-z])|[$0-9_a-df-z])|s(?:e(?:r(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-qs-z])|[$0-9_a-df-z])|t(?:e(?:r
    (?:s(?:e(?:c(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-df-z])|[$0-9_a-rt-z])|[$0-9_a-qs-z])|o
    [$0-9_a-z]|[$0-9_a-df-np-z])|[$0-9_a-ce-mo-ru-z])|s(?:n(?:u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|
    [$0-9_a-tv-z])|[$0-9_a-mo-z])|[$0-9_a-mo-rt-z])|j(?:o(?:i(?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-hj-z])|
    [$0-9_a-np-z])|l(?:e(?:f(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-eg-z])|i(?:k(?:e[$0-9_a-z]|[$0-9_a-df-z])|m(?:i
    (?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-hj-z])|[$0-9_a-jln-z])|[$0-9_a-df-hj-z])|m(?:a(?:t(?:c(?:h[$0-9_a-z]|
    [$0-9_a-gi-z])|[$0-9_a-bd-z])|[$0-9_a-su-z])|[$0-9_b-z])|n(?:a(?:t(?:u(?:r(?:a(?:l[$0-9_a-z]|[$0-9_a-km-z])|
    [$0-9_b-z])|[$0-9_a-qs-z])|[$0-9_a-tv-z])|[$0-9_a-su-z])|o(?:t(?:h(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|
    [$0-9_a-mo-z])|[$0-9_a-hj-z])|n(?:u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|[$0-9_a-tv-z])|
    [$0-9_a-gi-mo-z])|[$0-9_a-su-z])|u(?:l(?:l[$0-9_a-z]|[$0-9_a-km-z])|[$0-9_a-km-z])|[$0-9_b-np-tv-z])|o(?:n
    [$0-9_a-z]|r(?:d(?:e(?:r[$0-9_a-z]|[$0-9_a-qs-z])|[$0-9_a-df-z])|[$0-9_a-ce-z])|u(?:t(?:e(?:r[$0-9_a-z]|
    [$0-9_a-qs-z])|[$0-9_a-df-z])|[$0-9_a-su-z])|[$0-9_a-mo-qs-tv-z])|p(?:r(?:i(?:m(?:a(?:r(?:y[$0-9_a-z]|
    [$0-9_a-xz])|[$0-9_a-qs-z])|[$0-9_b-z])|[$0-9_a-ln-z])|[$0-9_a-hj-z])|[$0-9_a-qs-z])|r(?:e(?:f(?:e(?:r(?:e(?:n
    (?:c(?:e(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-df-z])|[$0-9_a-bd-z])|[$0-9_a-mo-z])|[$0-9_a-df-z])|
    [$0-9_a-qs-z])|[$0-9_a-df-z])|g(?:e(?:x(?:p[$0-9_a-z]|[$0-9_a-oq-z])|[$0-9_a-wy-z])|[$0-9_a-df-z])|t(?:u(?:r
    (?:n(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])|[$0-9_a-mo-z])|[$0-9_a-qs-z])|
    [$0-9_a-tv-z])|[$0-9_a-eh-su-z])|i(?:g(?:h(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-gi-z])|[$0-9_a-fh-z])|
    [$0-9_a-df-hj-z])|s(?:e(?:l(?:e(?:c(?:t[$0-9_a-z]|[$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_a-df-z])|t[$0-9_a-z]|
    [$0-9_a-km-su-z])|[$0-9_a-df-z])|t(?:a(?:b(?:l(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-km-z])|[$0-9_ac-z])|h(?:e
    (?:n[$0-9_a-z]|[$0-9_a-mo-z])|[$0-9_a-df-z])|o[$0-9_a-z]|r(?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o(?:n[$0-9_a-z]|
    [$0-9_a-mo-z])|[$0-9_a-np-z])|[$0-9_a-hj-z])|[$0-9_a-su-z])|[$0-9_a-bd-z])|[$0-9_b-z])|[$0-9_a-rt-z])|
    [$0-9_a-mo-z])|[$0-9_b-z])|[$0-9_b-gi-np-qs-z])|u(?:n(?:i(?:o(?:n[$0-9_a-z]|[$0-9_a-mo-z])|q(?:u(?:e[$0-9_a-z]
    |[$0-9_a-df-z])|[$0-9_a-tv-z])|[$0-9_a-npr-z])|[$0-9_a-hj-z])|p(?:d(?:a(?:t(?:e[$0-9_a-z]|[$0-9_a-df-z])|
    [$0-9_a-su-z])|[$0-9_b-z])|[$0-9_a-ce-z])|s(?:i(?:n(?:g[$0-9_a-z]|[$0-9_a-fh-z])|[$0-9_a-mo-z])|[$0-9_a-hj-z])
    |[$0-9_a-moq-rt-z])|v(?:a(?:l(?:u(?:e(?:s[$0-9_a-z]|[$0-9_a-rt-z])|[$0-9_a-df-z])|[$0-9_a-tv-z])|[$0-9_a-km-z]
    )|[$0-9_b-z])|w(?:h(?:e(?:n[$0-9_a-z]|r(?:e[$0-9_a-z]|[$0-9_a-df-z])|[$0-9_a-mo-qs-z])|[$0-9_a-df-z])|i(?:n(?:
    d(?:o(?:w[$0-9_a-z]|[$0-9_a-vx-z])|[$0-9_a-np-z])|[$0-9_a-ce-z])|[$0-9_a-mo-z])|[$0-9_a-gj-z])|[_kqx-z]))
    [$0-9A-Z_a-z\x{80}-\x{10FFFF}]*|(?i-u:a(?:d(?:d)?|l(?:l|t(?:e(?:r)?)?)?|n(?:d)?|s|u(?:t(?:o(?:i(?:n(?:c(?:r(?:
    e(?:m(?:e(?:n(?:t)?)?)?)?)?)?)?)?)?)?)?)?|b(?:e(?:t(?:w(?:e(?:e(?:n)?)?)?)?)?)?|c(?:a(?:s(?:e)?)?|h(?:e(?:c(?:
    k)?)?)?|o(?:l(?:l(?:a(?:t(?:e)?)?)?)?|m(?:m(?:i(?:t)?)?)?|n(?:s(?:t(?:r(?:a(?:i(?:n(?:t)?)?)?)?)?)?)?)?|r(?:e
    (?:a(?:t(?:e)?)?)?|o(?:s(?:s)?)?)?)?|d(?:e(?:f(?:a(?:u(?:l(?:t)?)?)?|e(?:r(?:r(?:a(?:b(?:l(?:e)?)?)?)?)?)?)?|l
    (?:e(?:t(?:e)?)?)?)?|i(?:s(?:t(?:i(?:n(?:c(?:t)?)?)?)?)?)?|r(?:o(?:p)?)?)?|e(?:l(?:s(?:e)?)?|s(?:c(?:a(?:p(?:e
    )?)?)?)?|x(?:c(?:e(?:p(?:t)?)?)?|i(?:s(?:t(?:s)?)?)?)?)?|f(?:o(?:r(?:e(?:i(?:g(?:n)?)?)?)?)?|r(?:o(?:m)?)?|u
    (?:l(?:l)?)?)?|g(?:l(?:o(?:b)?)?|r(?:o(?:u(?:p)?)?)?)?|h(?:a(?:v(?:i(?:n(?:g)?)?)?)?)?|i(?:n(?:d(?:e(?:x(?:e
    (?:d)?)?)?)?|n(?:e(?:r)?)?|s(?:e(?:r(?:t)?)?)?|t(?:e(?:r(?:s(?:e(?:c(?:t)?)?)?)?)?|o)?)?|s(?:n(?:u(?:l(?:l)?)?
    )?)?)?|j(?:o(?:i(?:n)?)?)?|l(?:e(?:f(?:t)?)?|i(?:k(?:e)?|m(?:i(?:t)?)?)?)?|m(?:a(?:t(?:c(?:h)?)?)?)?|n(?:a(?:t
    (?:u(?:r(?:a(?:l)?)?)?)?)?|o(?:t(?:h(?:i(?:n(?:g)?)?)?|n(?:u(?:l(?:l)?)?)?)?)?|u(?:l(?:l)?)?)?|o(?:n|r(?:d(?:e
    (?:r)?)?)?|u(?:t(?:e(?:r)?)?)?)?|p(?:r(?:i(?:m(?:a(?:r(?:y)?)?)?)?)?)?|r(?:e(?:f(?:e(?:r(?:e(?:n(?:c(?:e(?:s)?
    )?)?)?)?)?)?|g(?:e(?:x(?:p)?)?)?|t(?:u(?:r(?:n(?:i(?:n(?:g)?)?)?)?)?)?)?|i(?:g(?:h(?:t)?)?)?)?|s(?:e(?:l(?:e
    (?:c(?:t)?)?)?|t)?)?|t(?:a(?:b(?:l(?:e)?)?)?|h(?:e(?:n)?)?|o|r(?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o(?:n)?)?)?)?)?)?
    )?)?)?)?|u(?:n(?:i(?:o(?:n)?|q(?:u(?:e)?)?)?)?|p(?:d(?:a(?:t(?:e)?)?)?)?|s(?:i(?:n(?:g)?)?)?)?|v(?:a(?:l(?:u
    (?:e(?:s)?)?)?)?)?|w(?:h(?:e(?:n|r(?:e)?)?)?|i(?:n(?:d(?:o(?:w)?)?)?)?)?)[\x{80}-\x{10FFFF}]
    [$0-9A-Z_a-z\x{80}-\x{10FFFF}]*|(?i-u:a(?:d|l(?:t(?:e)?)?|n|u(?:t(?:o(?:i(?:n(?:c(?:r(?:e(?:m(?:e(?:n)?)?)?)?)
    ?)?)?)?)?)?)?|b(?:e(?:t(?:w(?:e(?:e)?)?)?)?)?|c(?:a(?:s)?|h(?:e(?:c)?)?|o(?:l(?:l(?:a(?:t)?)?)?|m(?:m(?:i)?)?|
    n(?:s(?:t(?:r(?:a(?:i(?:n)?)?)?)?)?)?)?|r(?:e(?:a(?:t)?)?|o(?:s)?)?)?|d(?:e(?:f(?:a(?:u(?:l)?)?|e(?:r(?:r(?:a
    (?:b(?:l)?)?)?)?)?)?|l(?:e(?:t)?)?)?|i(?:s(?:t(?:i(?:n(?:c)?)?)?)?)?|r(?:o)?)?|e(?:l(?:s)?|s(?:c(?:a(?:p)?)?)?
    |x(?:c(?:e(?:p)?)?|i(?:s(?:t)?)?)?)?|f(?:o(?:r(?:e(?:i(?:g)?)?)?)?|r(?:o)?|u(?:l)?)?|g(?:l(?:o)?|r(?:o(?:u)?)?
    )?|h(?:a(?:v(?:i(?:n)?)?)?)?|i(?:n(?:d(?:e(?:x(?:e))?)?|n(?:e)?|s(?:e(?:r)?)?|t(?:e(?:r(?:s(?:e(?:c)?)?)?)?)?)
    |s(?:n(?:u(?:l)?)?))?|j(?:o(?:i)?)?|l(?:e(?:f)?|i(?:k|m(?:i)?)?)?|m(?:a(?:t(?:c)?)?)?|n(?:a(?:t(?:u(?:r(?:a)?)
    ?)?)?|o(?:t(?:h(?:i(?:n)?)?|n(?:u(?:l)?)?))?|u(?:l)?)?|o(?:r(?:d(?:e)?)|u(?:t(?:e)?)?)?|p(?:r(?:i(?:m(?:a(?:r)
    ?)?)?)?)?|r(?:e(?:f(?:e(?:r(?:e(?:n(?:c(?:e)?)?)?)?)?)?|g(?:e(?:x)?)?|t(?:u(?:r(?:n(?:i(?:n)?)?)?)?)?)?|i(?:g
    (?:h)?)?)?|s(?:e(?:l(?:e(?:c)?)?)?)?|t(?:a(?:b(?:l)?)?|h(?:e)?|r(?:a(?:n(?:s(?:a(?:c(?:t(?:i(?:o)?)?)?)?)?)?)?
    )?)?|u(?:n(?:i(?:o|q(?:u)?)?)?|p(?:d(?:a(?:t)?)?)?|s(?:i(?:n)?)?)?|v(?:a(?:l(?:u(?:e)?)?)?)?|w(?:h(?:e(?:r)?)?
    |i(?:n(?:d(?:o)?)?)?)?)(?-u:\b)|[\x{80}-\x{10FFFF}][$0-9A-Z_a-z\x{80}-\x{10FFFF}]*
                "
            )
        )]
        Word(&'a str),
        /// `LIKE_KW` or `MATCH`: `LIKE`, `GLOB`, `REGEXP`, `MATCH`, as an `ID` where SQLite does not read the operator.
        #[parse(_0 = (r"(?i-u)(?:like|glob|regexp|match)\b"))]
        Like(&'a str),
        /// `WINDOW`, an `ID` wherever SQLite's tokenizer does not read it as the keyword.
        #[parse(_0 = (r"(?i-u)window\b"))]
        Window(&'a str),
        /// `ID` in `"…"`, `[…]` or `` `…` ``.
        #[parse(_0 = (r#""(?:[^"]|"")*"|\[[^\]]*\]|`(?:[^`]|``)*`"#))]
        Quoted(&'a str),
        /// `STRING`, `'…'`.
        #[parse(_0 = (r"'(?:[^']|'')*'"))]
        Text(&'a str),
        /// `JOIN_KW`: `CROSS`, `FULL`, `INNER`, `LEFT`, `NATURAL`, `OUTER`, `RIGHT`.
        #[parse(_0 = (r"(?i-u)(?:cross|full|inner|left|natural|outer|right)\b"))]
        Join(&'a str),
        /// `INDEXED`.
        #[parse(_0 = (r"(?i-u)indexed\b"))]
        Indexed(&'a str),
    }
}

/// `vtabarg`: its tokens, maybe none; `Virtual` builds it by splitting its tokens at `,`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleArgument<'a>(pub BVec<'a, ModuleToken<'a>>);

spaced! {
    #[peggen(
        space = r"(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*",
        trim = neither,
    )]
    /// `transtype`.
    pub enum TransactionType {
        #[parse(r"(?i-u)deferred\b")]
        Deferred,
        #[parse(r"(?i-u)immediate\b")]
        Immediate,
        #[parse(r"(?i-u)exclusive\b")]
        Exclusive,
    }

    /// What `DROP` drops.
    pub enum Object {
        #[parse(r"(?i-u)table\b")]
        Table,
        #[parse(r"(?i-u)view\b")]
        View,
        #[parse(r"(?i-u)index\b")]
        Index,
        #[parse(r"(?i-u)trigger\b")]
        Trigger,
    }

    /// `trigger_time`.
    pub enum TriggerTime {
        #[parse(r"(?i-u)before\b")]
        Before,
        #[parse(r"(?i-u)after\b")]
        After,
        #[parse(r"(?i-u)instead\b" r"(?i-u)of\b")]
        Instead,
    }

    /// `table_option`: the two unquoted words `parse.y` accepts.
    pub enum TableOption {
        /// `WITHOUT ROWID`.
        #[parse(r"(?i-u)without\b" r"(?i-u)rowid\b")]
        Rowid,
        /// `STRICT`.
        #[parse(r"(?i-u)strict\b")]
        Strict,
    }

    /// `refact`: `SET NULL`, `SET DEFAULT`, `CASCADE`, `RESTRICT`, `NO ACTION`.
    pub enum RefAct {
        #[parse(r"(?i-u)set\b" r"(?i-u)null\b")]
        Null,
        #[parse(r"(?i-u)set\b" r"(?i-u)default\b")]
        Default,
        #[parse(r"(?i-u)cascade\b")]
        Cascade,
        #[parse(r"(?i-u)restrict\b")]
        Restrict,
        #[parse(r"(?i-u)no\b" r"(?i-u)action\b")]
        Nothing,
    }

    /// `defer_subclause`: false after `NOT`, then `init_deferred_pred_opt`.
    #[parse(
        _0 = (r"(?i-u)not\b" ; |found: Option<&str>| found.is_none())? r"(?i-u)deferrable\b"
        _1 = (InitDeferred ; |found| found)?
    )]
    pub struct DeferSubclause(pub bool, pub Option<InitDeferred>);

    /// `INITIALLY DEFERRED`, `INITIALLY IMMEDIATE`.
    pub enum InitDeferred {
        #[parse(r"(?i-u)initially\b" r"(?i-u)deferred\b")]
        Deferred,
        #[parse(r"(?i-u)initially\b" r"(?i-u)immediate\b")]
        Immediate,
    }

    /// `resolvetype` and `raisetype`.
    pub enum ResolveType {
        #[parse(r"(?i-u)rollback\b")]
        Rollback,
        #[parse(r"(?i-u)abort\b")]
        Abort,
        #[parse(r"(?i-u)fail\b")]
        Fail,
        #[parse(r"(?i-u)ignore\b")]
        Ignore,
        #[parse(r"(?i-u)replace\b")]
        Replace,
    }

    /// `sortorder`.
    pub enum SortOrder {
        #[parse(r"(?i-u)asc\b")]
        Asc,
        #[parse(r"(?i-u)desc\b")]
        Desc,
    }

    /// `nulls`.
    pub enum NullsOrder {
        #[parse(r"(?i-u)nulls\b" r"(?i-u)first\b")]
        First,
        #[parse(r"(?i-u)nulls\b" r"(?i-u)last\b")]
        Last,
    }

    /// `multiselect_op`: `UNION ALL`, `UNION`, `EXCEPT`, `INTERSECT`.
    pub enum CompoundOperator {
        #[parse(r"(?i-u)union\b" r"(?i-u)all\b")]
        All,
        #[parse(r"(?i-u)union\b")]
        Union,
        #[parse(r"(?i-u)except\b")]
        Except,
        #[parse(r"(?i-u)intersect\b")]
        Intersect,
    }

    /// `wqas`: `AS MATERIALIZED`, `AS NOT MATERIALIZED`, `AS`.
    pub enum Materialized {
        #[parse(r"(?i-u)as\b" r"(?i-u)materialized\b")]
        Always,
        #[parse(r"(?i-u)as\b" r"(?i-u)not\b" r"(?i-u)materialized\b")]
        Never,
        #[parse(r"(?i-u)as\b")]
        Default,
    }

    /// `distinct`.
    pub enum Distinctness {
        #[parse(r"(?i-u)distinct\b")]
        Distinct,
        #[parse(r"(?i-u)all\b")]
        All,
    }

    /// `joinop`, as `sqlite3JoinType` reads its words.
    pub enum JoinOperator {
        /// `COMMA`.
        #[parse(",")]
        Comma,
        /// `JOIN` after up to three unquoted `NATURAL`, `LEFT`, `RIGHT`, `FULL`, `OUTER`, `INNER`, `CROSS`, in any
        /// order, `OUTER` only with `LEFT`, `RIGHT` or `FULL` and never with `INNER` or `CROSS`: whether `NATURAL`,
        /// the kind. `sqlident.py join` prints its regex.
        #[parse(
            r"(?x)
    (?:(?:(?i-u:natural|inner|cross)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:
    [^*]|\*+[^*/])*\**\z)*){0,3}|(?i-u:left|right|full)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*
    +[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*(?:(?i-u:natural|outer|left|right|full)(?-u:\b)(?:[\t\n\x0C\r\x20]|--
    [^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*){0,2}|(?i-u:natural|outer)(?-u:\b)(?:
    [\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*(?i-u:left|right|full
    )(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*(?:(?i-u:
    natural|outer|left|right|full)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:
    [^*]|\*+[^*/])*\**\z)*)?|(?i-u:natural|outer)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:[^*]|\*+[^*/]
    )*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*(?i-u:natural|outer)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:\n|\z)|/\*(?:
    [^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*(?i-u:left|right|full)(?-u:\b)(?:[\t\n\x0C\r\x20]|--[^\n]*(?:
    \n|\z)|/\*(?:[^*]|\*+[^*/])*\*+/|/\*(?:[^*]|\*+[^*/])*\**\z)*)(?i-u:join)(?-u:\b)
            " |text| joinkind(text)
        )]
        Join(bool, JoinKind),
    }

    /// `range_or_rows`.
    pub enum FrameMode {
        #[parse(r"(?i-u)range\b")]
        Range,
        #[parse(r"(?i-u)rows\b")]
        Rows,
        #[parse(r"(?i-u)groups\b")]
        Groups,
    }

    /// `frame_exclude`: `NO OTHERS`, `CURRENT ROW`, `GROUP`, `TIES`.
    pub enum FrameExclude {
        #[parse(r"(?i-u)no\b" r"(?i-u)others\b")]
        Others,
        #[parse(r"(?i-u)current\b" r"(?i-u)row\b")]
        Current,
        #[parse(r"(?i-u)group\b")]
        Group,
        #[parse(r"(?i-u)ties\b")]
        Ties,
    }

    /// A binary operator; `Same` is `IS NOT DISTINCT FROM`, `Distinct` is `IS DISTINCT FROM`, `Arrows` is `->>`.
    pub enum Operator {
        #[parse(r"(?i-u)is\b" r"(?i-u)not\b" r"(?i-u)distinct\b" r"(?i-u)from\b")]
        Same,
        #[parse(r"(?i-u)is\b" r"(?i-u)distinct\b" r"(?i-u)from\b")]
        Distinct,
        #[parse(r"(?i-u)is\b" r"(?i-u)not\b")]
        Isnot,
        #[parse(r"(?i-u)is\b")]
        Is,
        #[parse(r"==?")]
        Eq,
        #[parse(r"!=|<>")]
        Ne,
        #[parse("<=")]
        Le,
        #[parse(">=")]
        Ge,
        #[parse("<")]
        Lt,
        #[parse(">")]
        Gt,
        #[parse("<<")]
        Lshift,
        #[parse(">>")]
        Rshift,
        #[parse("&")]
        Bitand,
        #[parse("|")]
        Bitor,
        #[parse("+")]
        Plus,
        #[parse("-")]
        Minus,
        #[parse("*")]
        Star,
        #[parse("/")]
        Slash,
        #[parse("%")]
        Rem,
        #[parse("||")]
        Concat,
        #[parse("->>")]
        Arrows,
        #[parse("->")]
        Arrow,
    }

    /// `BITNOT`, `PLUS`, `MINUS` before an expression.
    pub enum UnaryOperator {
        #[parse("~")]
        Invert,
        #[parse("+")]
        Positive,
        #[parse("-")]
        Negative,
    }

    /// `LIKE_KW|MATCH`: `LIKE`, `GLOB`, `REGEXP`, `MATCH`.
    pub enum LikeOperator {
        #[parse(r"(?i-u)like\b")]
        Like,
        #[parse(r"(?i-u)glob\b")]
        Glob,
        #[parse(r"(?i-u)regexp\b")]
        Regexp,
        #[parse(r"(?i-u)match\b")]
        Match,
    }
}

#[cfg(test)]
mod correct {
    use super::*;

    /// **Expression** an entry point for the expression precedence test
    /// - `'a` lifetime of the input and arena
    #[peggen(root, extra = &'a Bump)]
    #[parse(_0)]
    struct Expression<'a>(Expr<'a>);

    /// 2000 pseudo-random expressions over every operator of `Expr`, printed with parentheses only where
    /// `parse.y`'s precedence needs them, parse back as the tree printed, with `Parens` where a parenthesis stands.
    #[test]
    fn precedence() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..2000 {
            let bump = Bump::new();
            let expr = tree(&mut seed, 4, &bump);
            let mut text = String::new();
            let want = print(&expr, 0, true, false, &mut text, &bump);
            let found = peggen::parse::<Expression, &Bump>(text.trim(), &mut &bump).map(|(tree, _)| tree.0);
            assert_eq!(found.ok(), Some(want), "{text}");
        }
    }

    /// One statement per `cmd` rule of `parse.y` parses as a `Script` of one `Command`; statements SQLite rejects
    /// as it builds its tree fail: `SELECT 1 +`, `SELECT a like FROM t`, `SELECT 1 ORDER BY 1 UNION SELECT 2`,
    /// `SELECT * FROM a LEFT INNER JOIN b`, `SELECT * FROM t ON 1`, `SELECT ?0`, `CREATE TABLE t(a) WITHOUT x`.
    #[test]
    fn statements() {
        let count = |text: &str| {
            let bump = Bump::new();
            peggen::parse::<Script, &Bump>(text, &mut &bump).map(|(script, _)| script.0.len()).ok()
        };
        for text in ["", " -- only a comment", "/* empty */ ; ;"] {
            assert_eq!(count(text), Some(0), "{text}");
        }
        assert_eq!(count(";SELECT 1;; /* gap */ ; SELECT 2;;"), Some(2));
        let good = [
            "BEGIN", "BEGIN IMMEDIATE TRANSACTION t", "COMMIT", "END TRANSACTION", "ROLLBACK",
            "ROLLBACK TO SAVEPOINT s", "SAVEPOINT s", "RELEASE s", "RELEASE SAVEPOINT s",
            "CREATE TEMP TABLE IF NOT EXISTS main.t(a INTEGER PRIMARY KEY DESC ON CONFLICT FAIL AUTOINCREMENT, \
             b VARCHAR(10, -2) NOT NULL DEFAULT -1 COLLATE nocase, c REFERENCES u(x) ON DELETE CASCADE MATCH full \
             DEFERRABLE INITIALLY DEFERRED, d AS (a + 1) STORED, e generated, CONSTRAINT k UNIQUE (b, c) ON \
             CONFLICT IGNORE CHECK (a > 0), FOREIGN KEY (d) REFERENCES u) WITHOUT ROWID, STRICT",
            "CREATE TABLE t AS SELECT 1", "DROP TABLE IF EXISTS t", "CREATE VIEW v(a) AS SELECT 1", "DROP VIEW v",
            "SELECT DISTINCT a AS x, b y, t.*, * FROM t AS u INDEXED BY i NATURAL LEFT OUTER JOIN (SELECT 1) w \
             USING (a), f(1) WHERE a GROUP BY a HAVING b WINDOW w AS (PARTITION BY a ORDER BY b ROWS BETWEEN 1 \
             PRECEDING AND CURRENT ROW EXCLUDE TIES) ORDER BY a DESC NULLS LAST LIMIT 1 OFFSET 2",
            "WITH RECURSIVE r(n) AS MATERIALIZED (SELECT 1 UNION ALL SELECT n + 1 FROM r) SELECT * FROM r",
            "VALUES (1, 2), (3, 4) UNION SELECT 5, 6",
            "WITH x AS (SELECT 1) DELETE FROM t AS u INDEXED BY i WHERE a RETURNING *",
            "UPDATE OR IGNORE t SET a = 1, (b, c) = (2, 3) FROM u WHERE d RETURNING a",
            "INSERT OR REPLACE INTO t(a, b) VALUES (1, 2) ON CONFLICT (a) WHERE b DO UPDATE SET b = 3 \
             ON CONFLICT DO NOTHING RETURNING *",
            "REPLACE INTO t DEFAULT VALUES",
            "CREATE UNIQUE INDEX IF NOT EXISTS i ON t(a COLLATE nocase ASC, b) WHERE c", "DROP INDEX i",
            "VACUUM", "VACUUM main INTO 'f'", "PRAGMA cache_size = -2000", "PRAGMA main.table_info(t)",
            "PRAGMA foreign_keys = on",
            "CREATE TRIGGER IF NOT EXISTS g INSTEAD OF UPDATE OF a, b ON v FOR EACH ROW WHEN new.a BEGIN \
             UPDATE t SET a = 1; INSERT INTO t SELECT 1; DELETE FROM t WHERE a; SELECT RAISE(ABORT, 'x'); END",
            "DROP TRIGGER g", "ATTACH DATABASE 'f' AS d KEY 'k'", "DETACH d", "REINDEX", "REINDEX main.t", "ANALYZE",
            "ANALYZE t", "ALTER TABLE t RENAME TO u", "ALTER TABLE t ADD COLUMN c INT NOT NULL",
            "ALTER TABLE t DROP COLUMN c", "ALTER TABLE t RENAME COLUMN a TO b", "ALTER TABLE t DROP CONSTRAINT k",
            "ALTER TABLE t ALTER COLUMN a DROP NOT NULL", "ALTER TABLE t ALTER a SET NOT NULL ON CONFLICT ABORT",
            "ALTER TABLE t ADD CONSTRAINT k CHECK (a > 0)", "ALTER TABLE t ADD CHECK (a > 0) ON CONFLICT ROLLBACK",
            "CREATE VIRTUAL TABLE IF NOT EXISTS v USING fts5(a, b; c, (d, e))", "CREATE VIRTUAL TABLE v USING m",
            "EXPLAIN QUERY PLAN SELECT 1", "EXPLAIN SELECT 1",
            "SELECT CAST(a AS INT), CASE a WHEN 1 THEN 2 ELSE 3 END, EXISTS (SELECT 1), (SELECT 1), (1, 2), \
             count(*) FILTER (WHERE a) OVER w, count(DISTINCT a ORDER BY b), max(ALL a, b) OVER (w), x'00', ?1, \
             :a, @b, $c::d(e), #f, current_time, a.b.c, a IN t, a NOT IN (1), a IN (SELECT 1), a BETWEEN 1 AND 2, \
             a LIKE b ESCAPE c, a ISNULL, a NOT NULL, a COLLATE x, -a, ~a, a ->> b, 1_000.5e1_0, .5, 1.",
        ];
        for text in good {
            assert_eq!(count(text), Some(1), "{text}");
        }
        let bad = [
            "SELECT 1 +", "SELECT a like FROM t", "SELECT 1 ORDER BY 1 UNION SELECT 2",
            "SELECT * FROM a LEFT INNER JOIN b", "SELECT * FROM t ON 1", "SELECT ?0", "CREATE TABLE t(a) WITHOUT x",
            "SELECT cast FROM t", "CREATE TABLE if(x)", "INSERT INTO t SELECT * FROM u ON CONFLICT DO NOTHING",
            "DELETE FROM t ORDER BY a", "SELECT #1", "SELECT count(DISTINCT a) OVER ()",
            "SELECT sum(a) OVER (ROWS 1 FOLLOWING)", "CREATE VIEW v(a COLLATE x) AS SELECT 1",
            "CREATE TRIGGER g AFTER INSERT ON t BEGIN DELETE FROM t INDEXED BY i; END", "SELECT 1_", "SELECT 1._5",
            "SELECT ?32767", "SELECT * FROM a OUTER JOIN b",
        ];
        for text in bad {
            assert_eq!(count(text), None, "{text}");
        }
    }

    /// A xorshift step.
    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// A pseudo-random expression at most `depth` deep, over the operator, prefix, postfix and atom variants, in
    /// `bump`.
    fn tree<'b>(seed: &mut u64, depth: u32, bump: &'b Bump) -> Expr<'b> {
        let pick = |seed: &mut u64, count: usize| (random(seed) % count as u64) as usize;
        let kid = |seed: &mut u64| -> &'b Expr<'b> { bump.alloc(tree(seed, depth - 1, bump)) };
        if depth == 0 || pick(seed, 6) == 0 {
            return match pick(seed, 2) {
                0 => Expr::Id(Name::Word(["a", "b", "c"][pick(seed, 3)])),
                _ => Expr::Literal(Literal::Number(["1", "2"][pick(seed, 2)])),
            };
        }
        use Operator::*;
        let binary = [&[Same, Distinct, Isnot, Is, Eq, Ne][..], &[Le, Ge, Lt, Gt], &[Lshift, Rshift, Bitand, Bitor],
            &[Plus, Minus], &[Star, Slash, Rem], &[Concat, Arrows, Arrow]];
        let likes = [LikeOperator::Like, LikeOperator::Glob, LikeOperator::Regexp, LikeOperator::Match];
        let unary = [UnaryOperator::Invert, UnaryOperator::Positive, UnaryOperator::Negative];
        match pick(seed, 13) {
            0 => Expr::Or(kid(seed), kid(seed)),
            1 => Expr::And(kid(seed), kid(seed)),
            2 => Expr::Not(kid(seed)),
            3 => {
                let (left, flip) = (kid(seed), pick(seed, 2) == 0);
                let (kind, right) = (likes[pick(seed, 4)].clone(), kid(seed));
                Expr::Like(left, flip, kind, right, (pick(seed, 2) == 0).then(|| kid(seed)))
            }
            4 => Expr::Between(kid(seed), pick(seed, 2) == 0, kid(seed), kid(seed)),
            5 => {
                let (left, flip) = (kid(seed), pick(seed, 2) == 0);
                let items = (0..pick(seed, 3)).map(|_| tree(seed, depth - 1, bump));
                Expr::Inlist(left, flip, BVec::from_iter_in(items, bump))
            }
            6 => Expr::Isnull(kid(seed)),
            7 => Expr::Notnull(kid(seed)),
            8 => Expr::Collate(kid(seed), Name::Word("x")),
            9 => Expr::Unary(unary[pick(seed, 3)].clone(), kid(seed)),
            _ => {
                let level = pick(seed, binary.len());
                let kind = binary[level][pick(seed, binary[level].len())].clone();
                let (left, right) = (kid(seed), kid(seed));
                match level {
                    0 => Expr::Equality(left, kind, right),
                    1 => Expr::Compare(left, kind, right),
                    2 => Expr::Bitwise(left, kind, right),
                    3 => Expr::Sum(left, kind, right),
                    4 => Expr::Product(left, kind, right),
                    _ => Expr::Concat(left, kind, right),
                }
            }
        }
    }

    /// Appends `expr` to `out` as an operand that binds at least as tight as `floor`, where a `NOT` may start
    /// without parentheses when `open`, and an operator `NOT` would take in follows when `follow`; in parentheses
    /// otherwise. Returns the tree `out` reads as, in `bump`.
    /// SADDLER: SHAME(MANYARG), SHAME(TALLFUNC)
    fn print<'b>(expr: &Expr<'b>, floor: u8, open: bool, follow: bool, out: &mut String, bump: &'b Bump) -> Expr<'b> {
        let not = matches!(expr, Expr::Not(_));
        if (level(expr) < floor && !(not && open)) || (not && follow) {
            out.push_str("( ");
            let inner = print(expr, 0, true, false, out, bump);
            out.push_str(" )");
            return Expr::Parens(BVec::from_iter_in([inner], bump));
        }
        let word = |text: &str, out: &mut String| {
            out.push(' ');
            out.push_str(text);
            out.push(' ');
        };
        let side = |expr: &Expr<'b>, floor, open, follow, out: &mut String| -> &'b Expr<'b> {
            bump.alloc(print(expr, floor, open, follow, out, bump))
        };
        match expr {
            Expr::Or(left, right) | Expr::And(left, right) => {
                let (tight, text) = if matches!(expr, Expr::Or(..)) { (1, "OR") } else { (2, "AND") };
                let left = side(left, tight, false, false, out);
                word(text, out);
                let right = side(right, tight + 1, true, follow, out);
                if tight == 1 { Expr::Or(left, right) } else { Expr::And(left, right) }
            }
            Expr::Not(inner) => {
                word("NOT", out);
                Expr::Not(side(inner, 3, true, follow, out))
            }
            Expr::Like(left, flip, kind, right, escape) => {
                let left = side(left, 4, false, true, out);
                word(if *flip { "NOT" } else { "" }, out);
                word(["LIKE", "GLOB", "REGEXP", "MATCH"][kind.clone() as usize], out);
                let right = side(right, 5, true, follow && escape.is_none(), out);
                let escape = escape.as_ref().map(|escape| {
                    word("ESCAPE", out);
                    side(escape, 5, true, follow, out)
                });
                Expr::Like(left, *flip, kind.clone(), right, escape)
            }
            Expr::Between(left, flip, low, high) => {
                let left = side(left, 4, false, true, out);
                word(if *flip { "NOT BETWEEN" } else { "BETWEEN" }, out);
                let low = side(low, 3, true, false, out);
                word("AND", out);
                Expr::Between(left, *flip, low, side(high, 5, true, follow, out))
            }
            Expr::Inlist(left, flip, list) => {
                let left = side(left, 4, false, true, out);
                word(if *flip { "NOT IN (" } else { "IN (" }, out);
                let mut items = BVec::new_in(bump);
                for (at, item) in list.iter().enumerate() {
                    word(if at > 0 { "," } else { "" }, out);
                    items.push(print(item, 0, true, false, out, bump));
                }
                word(")", out);
                Expr::Inlist(left, *flip, items)
            }
            Expr::Isnull(left) => {
                let left = side(left, 4, false, true, out);
                word("ISNULL", out);
                Expr::Isnull(left)
            }
            Expr::Notnull(left) => {
                let left = side(left, 4, false, true, out);
                word(if out.len() % 2 == 0 { "NOTNULL" } else { "NOT NULL" }, out);
                Expr::Notnull(left)
            }
            Expr::Collate(left, name) => {
                let left = side(left, 11, false, true, out);
                word("COLLATE x", out);
                Expr::Collate(left, name.clone())
            }
            Expr::Unary(kind, inner) => {
                word(["~", "+", "-"][kind.clone() as usize], out);
                Expr::Unary(kind.clone(), side(inner, 12, true, follow, out))
            }
            Expr::Equality(left, kind, right) | Expr::Compare(left, kind, right) | Expr::Bitwise(left, kind, right)
            | Expr::Sum(left, kind, right) | Expr::Product(left, kind, right) | Expr::Concat(left, kind, right) => {
                let tight = level(expr);
                let left = side(left, tight, false, true, out);
                let texts = [
                    "IS NOT DISTINCT FROM", "IS DISTINCT FROM", "IS NOT", "IS", "=", "<>", "<=", ">=", "<", ">", "<<",
                    ">>", "&", "|", "+", "-", "*", "/", "%", "||", "->>", "->",
                ];
                word(texts[kind.clone() as usize], out);
                let right = side(right, tight + 1 + (tight == 5) as u8, *kind != Operator::Is, follow, out);
                match expr {
                    Expr::Equality(..) => Expr::Equality(left, kind.clone(), right),
                    Expr::Compare(..) => Expr::Compare(left, kind.clone(), right),
                    Expr::Bitwise(..) => Expr::Bitwise(left, kind.clone(), right),
                    Expr::Sum(..) => Expr::Sum(left, kind.clone(), right),
                    Expr::Product(..) => Expr::Product(left, kind.clone(), right),
                    _ => Expr::Concat(left, kind.clone(), right),
                }
            }
            Expr::Id(Name::Word(text)) | Expr::Literal(Literal::Number(text)) => {
                out.push_str(text);
                expr.clone()
            }
            other => panic!("tree makes no {other:?}"),
        }
    }

    /// How tight `expr` binds: 1 for `OR` up to 12 for the unary operators, 13 for atoms.
    fn level(expr: &Expr) -> u8 {
        match expr {
            Expr::Or(..) => 1,
            Expr::And(..) => 2,
            Expr::Not(..) => 3,
            Expr::Equality(..) | Expr::Like(..) | Expr::Between(..) | Expr::Inselect(..) | Expr::Inlist(..)
            | Expr::Intable(..) | Expr::Isnull(..) | Expr::Notnull(..) => 4,
            Expr::Compare(..) => 5,
            Expr::Bitwise(..) => 7,
            Expr::Sum(..) => 8,
            Expr::Product(..) => 9,
            Expr::Concat(..) => 10,
            Expr::Collate(..) => 11,
            Expr::Unary(..) => 12,
            _ => 13,
        }
    }
}
