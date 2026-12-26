//! One module for each kind of branch, target and number of values.

/// The kinds of branch: a name, whether the last value is a reference, and the
/// code. VALUES is what the branch takes along to `$l`.
const BRANCHES: [(&str, bool, &str); 10] = [
    ("br", false, "VALUES br $l"),
    ("br_if", false, "VALUES i32.const 1 br_if $l"),
    ("br_table", false, "VALUES i32.const 1 br_table $l $l $l"),
    ("br_on_null", false, "VALUES ref.null func br_on_null $l"),
    ("br_on_non_null", true, "VALUES br_on_non_null $l"),
    ("br_on_cast", true, "VALUES br_on_cast $l anyref (ref i31)"),
    (
        "br_on_cast_fail",
        true,
        "VALUES br_on_cast_fail $l anyref (ref struct)",
    ),
    (
        "throw",
        false,
        "try_table (catch $e $l) VALUES throw $e end",
    ),
    (
        "throw_ref",
        false,
        "try_table (catch $e $l)
           block $h (result exnref) try_table (catch_all_ref $h) VALUES throw $e end unreachable end
           throw_ref
         end",
    ),
    (
        "throw in a called function",
        false,
        "try_table (catch $e $l) VALUES call $throw end",
    ),
];

/// A name, the module's text, and what its export `f` returns.
///
/// A branch takes the numbers 1 to `count` along and leaves a 9 behind. The
/// 1000 lies below the block and has to be there afterwards.
pub fn all() -> Vec<(String, String, i32)> {
    let mut modules = Vec::new();
    for (kind, last_is_reference, code) in BRANCHES {
        for count in [0, 1, 3] {
            if last_is_reference && count == 0 {
                continue;
            }
            let reference = |i| last_is_reference && i == count;
            let types: String =
                (1..=count).map(|i| if reference(i) { " anyref" } else { " i32" }).collect();
            let values: String = (1..=count)
                .map(|i| {
                    format!(
                        " i32.const {i}{}",
                        if reference(i) { " ref.i31" } else { "" }
                    )
                })
                .collect();
            let read = if last_is_reference { "ref.cast (ref i31) i31.get_u" } else { "" };
            let add = "i32.add ".repeat(count);
            let locals: String = (0..count).map(|i| format!(" local.get {i}")).collect();
            let branch = format!(
                "i32.const 9 {} unreachable",
                code.replace("VALUES", &values)
            );
            // Outside every block, label 0 is the function itself
            let function = branch.replace("$l", "0");
            let mut add_module = |target: &str, block: &str, body: &str| {
                modules.push((
                    format!("{kind} with {count} values to {target}"),
                    format!(
                        "(module (type $b (func {block})) (tag $e (param{types}))
                           (func $throw (param{types}) {locals} throw $e)
                           (func $g (result{types}) {function})
                           (func (export \"f\") (result i32) (local $n i32) (local $s i32)
                             i32.const 1000 {body}))"
                    ),
                    1000 + (1..=count as i32).sum::<i32>(),
                ));
            };
            for parameters in [0, 2] {
                let block = format!("(param{}) (result{types})", " i32".repeat(parameters));
                let before = "i32.const 7 ".repeat(parameters);
                let drop = "drop ".repeat(parameters);
                for (target, open, close) in [
                    ("a block", "block", "end"),
                    ("an if", "i32.const 1 if", "else unreachable end"),
                    ("an else", "i32.const 0 if", "end"),
                    ("a try_table", "try_table", "end"),
                ] {
                    let then = if target == "an else" { "unreachable else" } else { "" };
                    add_module(
                        &format!("{target} with {parameters} parameters"),
                        &block,
                        &format!(
                            "{before}{open} $l (type $b) {then} {drop}{branch} {close} {read} {add}"
                        ),
                    );
                }
            }
            // The second round adds the values up and leaves
            add_module(
                "a loop",
                &format!("(param{types})"),
                &format!(
                    "block $out (result i32) {values}
                       loop $l (type $b)
                         {read} {} local.set $s
                         local.get $n i32.const 1 i32.add local.tee $n
                         i32.const 2 i32.eq if local.get $s br $out end
                         {branch}
                       end unreachable
                     end i32.add",
                    if count == 0 { "i32.const 0".into() } else { "i32.add ".repeat(count - 1) }
                ),
            );
            add_module("the function", "", &format!("call $g {read} {add}"));
        }
    }
    modules
}
