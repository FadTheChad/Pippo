//! LaTeX math → Typst math via mitex.

use super::{markdown::string_literal, world::NoteWorld};
use std::sync::LazyLock;
use typst::comemo::Track;
use typst::engine::Sink;
use typst::foundations::{Context, Scope, Value};
use typst::introspection::{EmptyIntrospector, Introspector};
use typst::routines::SpanMode;
use typst::syntax::ast::AstNode;
use typst::syntax::{ast, parse, Span, SyntaxKind as K, SyntaxMode, SyntaxNode};
use typst::World;

/// Typst definitions the converted math relies on; prepended to every document.
// MiTeX 0.2.4's specs/latex/standard.typ supplies these names in its eval
// scope. Define the math-only subset locally: no plugin, imports or eval.
pub const PRELUDE: &str = r#"
#let mitexsqrt(..xs) = {
  let args = xs.pos()
  if args.len() == 1 { math.sqrt(args.first()) } else {
    // MiTeX includes the literal square brackets in the optional index.
    math.root(args.first().children.slice(1, -1).sum(default: []), args.last())
  }
}
#let mitexmathbf(x) = math.bold(math.upright(x))
#let mitexdisplay = math.display
#let mitexinline = math.inline
#let mitexscript = math.script
#let mitexsscript = math.sscript
#let mitexbold = math.bold
#let mitexupright = math.upright
#let mitexitalic = math.italic
#let mitexsans = math.sans
#let mitexfrak = math.frak
#let mitexmono = math.mono
#let mitexcal = math.cal
#let dfrac(a, b) = math.display(math.frac(a, b))
#let cfrac = dfrac
#let tfrac(a, b) = math.inline(math.frac(a, b))
#let dbinom(a, b) = math.display(math.binom(a, b))
#let tbinom(a, b) = math.inline(math.binom(a, b))
#let operatorname(x) = math.op(math.upright(x))
#let operatornamewithlimits(x) = math.op(math.upright(x), limits: true)
#let argmin = math.op("arg min", limits: true)
#let argmax = math.op("arg max", limits: true)
// MiTeX uses the pre-0.13 names angle.l/r as well as angle itself.
#let angle = symbol("∠", ("l", "⟨"), ("r", "⟩"), ("arc", "∡"), ("spheric", "∢"))
#let negthinspace = h(-1em / 6)
#let aligned(x) = x
#let substack(x) = x
#let matrix = math.mat.with(delim: none)
#let pmatrix = math.mat
#let bmatrix = math.mat.with(delim: "[")
#let Bmatrix = math.mat.with(delim: "{")
#let vmatrix = math.mat.with(delim: "|")
#let Vmatrix = math.mat.with(delim: "‖")
#let smallmatrix(..rows) = math.inline(matrix(..rows))
#let rcases = math.cases.with(reverse: true)
#let mitexoverbrace(x) = math.limits(math.overbrace(x))
#let mitexunderbrace(x) = math.limits(math.underbrace(x))
#let big(x) = math.lr(size: 1.2em, x)
#let Big(x) = math.lr(size: 1.8em, x)
#let bigg(x) = math.lr(size: 2.4em, x)
#let Bigg(x) = math.lr(size: 3em, x)
#let middle = math.mid
#let textmath(x) = x
#let textnormal = textmath
#let textmd = textmath
#let textrm = textmath
#let textup = textmath
#let textbf = strong
#let textit = emph
"#;

const MATRICES: &[&str] = &[
    "matrix",
    "pmatrix",
    "bmatrix",
    "Bmatrix",
    "vmatrix",
    "Vmatrix",
    "smallmatrix",
];

// MiTeX's recursive parser has no depth limit. Also keep it out of the
// document-mode handlers (e.g. includegraphics assumes a braced argument).
fn convertible(input: &str) -> bool {
    // Row separators add height, not nesting. Keep them out of the parser's
    // complexity budget, but bound the number of rows independently.
    if input.is_empty()
        || input.len() > 8192
        || input.matches(r"\\").take(256).count() == 256
        || input
            .split(r"\\")
            .flat_map(str::bytes)
            .filter(|b| matches!(b, b'{' | b'[' | b'(' | b'\\' | b'_' | b'^' | b'\''))
            .take(129)
            .count()
            > 128
    {
        return false;
    }
    let mut depth = 0usize;
    let mut envs = Vec::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => return false,
            '}' => depth -= 1,
            '%' | '$' => return false,
            '\\' => {
                let rest = chars.as_str();
                let n = rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphabetic() || *b == b'@')
                    .count();
                if n == 0 {
                    chars.next();
                    continue;
                }
                chars = rest[n..].chars();
                match &rest[..n] {
                    "begin" | "end" => {
                        let Some((name, tail)) = chars
                            .as_str()
                            .trim_start()
                            .strip_prefix('{')
                            .and_then(|s| s.split_once('}'))
                        else {
                            return false;
                        };
                        if !MATRICES.contains(&name)
                            && !matches!(
                                name,
                                "aligned"
                                    | "align"
                                    | "align*"
                                    | "gather"
                                    | "gathered"
                                    | "split"
                                    | "equation"
                                    | "equation*"
                                    | "cases"
                                    | "rcases"
                            )
                        {
                            return false;
                        }
                        if &rest[..n] == "begin" {
                            envs.push(name);
                        } else if envs.pop() != Some(name) {
                            return false;
                        }
                        chars = tail.chars();
                    }
                    "includegraphics"
                    | "label"
                    | "newcommand"
                    | "renewcommand"
                    | "def"
                    | "providecommand"
                    | "DeclareRobustCommand"
                    | "DeclareTextCommand"
                    | "DeclareTextCommandDefault"
                    | "ProvideTextCommand"
                    | "ProvideTextCommandDefault"
                    | "newenvironment"
                    | "renewenvironment"
                    | "AtEndOfClass"
                    | "AtEndOfPackage"
                    | "AtBeginDocument"
                    | "AtEndDocument" => return false,
                    s if s.starts_with("if") && s != "iff" => return false,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    depth == 0 && envs.is_empty()
}

// Only inert bindings from Typst's actual math scope are values. In
// particular, do not resolve global names or permit general method calls.
static WORLD: LazyLock<NoteWorld> = LazyLock::new(|| NoteWorld::new(String::new()));

fn inert_name(name: &str) -> bool {
    if matches!(name, "argmin" | "argmax" | "negthinspace") {
        return true;
    }
    if name.split('.').next() == Some("angle") {
        return matches!(
            name,
            "angle" | "angle.l" | "angle.r" | "angle.arc" | "angle.spheric"
        );
    }
    let mut parts = name.split('.');
    let Some(binding) = WORLD.library().math.scope().get(parts.next().unwrap()) else {
        return false;
    };
    match binding.read() {
        Value::Content(_) => parts.next().is_none(),
        Value::Symbol(sym) => parts
            .try_fold(sym.clone(), |s, modifier| s.modified((), modifier))
            .is_ok(),
        _ => false,
    }
}

#[rustfmt::skip]
const UNARY_CALLS: &[&str] = &[
    "lr", "middle", "big", "Big", "bigg", "Bigg", "aligned", "substack", "operatorname",
    "operatornamewithlimits", "limits", "scripts", "cancel", "mitexmathbf", "mitexdisplay",
    "mitexinline", "mitexscript", "mitexsscript", "mitexbold", "mitexitalic", "mitexupright",
    "mitexsans", "mitexfrak", "mitexmono", "mitexcal", "bold", "italic", "upright", "bb",
    "cal", "frak", "mono", "sans", "hat", "macron", "arrow", "arrow.l", "dot", "dot.double",
    "dot.triple", "dot.quad", "breve", "acute", "acute.double", "grave", "tilde", "caron",
    "circle", "overline", "underline", "mitexoverbrace", "mitexunderbrace",
];

fn safe_call(call: ast::MathCall<'_>) -> bool {
    let name = call.callee().to_untyped().full_text();
    let name = name.as_str();
    let matrix = MATRICES.contains(&name);
    let mut count = 0;
    for item in call.args().arg_items() {
        let ast::Arg::Pos(expr) = item.arg else {
            return false;
        };
        if (!matrix && item.ends_in_semicolon) || !safe_math(expr.to_untyped()) {
            return false;
        }
        count += 1;
    }
    match name {
        _ if matrix => count > 0,
        "cases" | "rcases" => count > 0,
        "frac" | "tfrac" | "dfrac" | "cfrac" | "binom" | "dbinom" | "tbinom" => count == 2,
        "mitexsqrt" => {
            let first = call
                .args()
                .arg_items()
                .next()
                .map(|a| a.arg.to_untyped().full_text());
            let bracketed = first
                .as_deref()
                .is_some_and(|s| s.trim().starts_with(r"\[") && s.trim().ends_with(r"\]"));
            if bracketed {
                count == 2
            } else {
                count == 1
            }
        }
        // These local helpers and builtin math functions all take one content argument.
        name if UNARY_CALLS.contains(&name) => count == 1,
        _ => false,
    }
}

// The one code-mode construct the converter needs is #textmath[plain text];
// (and its bold/italic variants). Never accept executable markup inside it.
fn safe_text(call: ast::FuncCall<'_>) -> bool {
    let ast::Expr::Ident(name) = call.callee() else {
        return false;
    };
    if !matches!(
        name.as_str(),
        "textmath" | "textbf" | "textit" | "textnormal" | "textmd" | "textrm" | "textup"
    ) {
        return false;
    }
    let mut args = call.args().items();
    let Some(ast::Arg::Pos(ast::Expr::ContentBlock(block))) = args.next() else {
        return false;
    };
    args.next().is_none()
        && block.body().to_untyped().children().all(|n| {
            matches!(
                n.kind(),
                K::Text | K::Escape | K::Space | K::SmartQuote | K::Shorthand
            )
        })
}

fn safe_math(node: &SyntaxNode) -> bool {
    match node.kind() {
        K::Math | K::MathAttach | K::MathDelimited | K::MathFrac | K::MathRoot => {
            node.children().all(safe_math)
        }
        K::MathText
        | K::MathShorthand
        | K::MathAlignPoint
        | K::MathPrimes
        | K::Escape
        | K::Space
        | K::Linebreak
        | K::LeftParen
        | K::RightParen
        | K::Hat
        | K::Underscore
        | K::Slash
        | K::Root => true,
        // The hash and terminating semicolon are siblings of the embedded
        // expression. Only safe_text accepts an expression in code mode.
        K::Hash | K::Semicolon => true,
        K::MathIdent | K::MathFieldAccess => inert_name(&node.full_text()),
        K::MathCall => safe_call(node.cast().unwrap()),
        K::FuncCall => safe_text(node.cast().unwrap()),
        _ => false,
    }
}

// A syntactically safe call can still fail evaluation (e.g. obsolete MiTeX
// argument conventions). Ask the same offline Typst library as the document,
// without laying out a page or touching fonts. Only checked ASTs reach here.
fn evaluable(markup: &str) -> bool {
    let world: &dyn World = &*WORLD;
    let introspector: &dyn Introspector = &EmptyIntrospector;
    let library = world.library();
    (library.routines.eval_string)(
        world.track(),
        library,
        Sink::new().track_mut(),
        introspector.track(),
        Context::none().track(),
        &format!("{PRELUDE}\n{markup}"),
        SpanMode::Uniform(Span::detached()),
        SyntaxMode::Markup,
        Scope::new(),
    )
    .is_ok()
}

fn formula(latex: &str, display: bool) -> Option<String> {
    let input = latex.trim();
    if !convertible(input) {
        return None;
    }
    // convertible rejects MiTeX's declarative macro and passthrough commands.
    let output = mitex::convert_math(input, None).ok()?;
    let body = output.trim();
    if body.is_empty() {
        return None;
    }
    let pad = if display { " " } else { "" };
    let markup = format!("${pad}{body}{pad}$");
    let root = parse(&markup);
    let [eq] = root.children().as_slice() else {
        return None;
    };
    let eq: ast::Equation = eq.cast()?;
    if root.diagnosis().errors || eq.block() != display || !safe_math(eq.body().to_untyped()) {
        return None;
    }
    // Plain math atoms carry no function signatures to check.
    if markup.contains(['(', '#']) && !evaluable(&markup) {
        return None;
    }
    Some(markup)
}

/// Typst markup for one formula, `$…$` included. Unconvertible input becomes
/// a monospace LaTeX fallback rather than an error.
pub fn to_typst(latex: &str, display: bool) -> String {
    formula(latex, display).unwrap_or_else(|| {
        let block = if display { "block: true, " } else { "" };
        format!("#raw({block}{})", string_literal(latex))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_and_local_definitions_compile_together() {
        let mut document = PRELUDE.to_owned();
        let samples = [
            r"\frac{\sqrt{x}}{\sqrt[3]{y}}",
            r"\dfrac{a}{b} + \tfrac{c}{d}",
            r"\sum\limits_{i=1}^n \int\nolimits_0^1 f_i(x)\,dx",
            r"\alpha + \Gamma + \varepsilon + \phi",
            r"\mathbf{x} \in \mathbb{R}, \mathcal{F}, \mathrm{d}t",
            r"\text{if this holds} \quad \textbf{then} \quad \textit{otherwise}",
            r"\sin x + \log y + \operatorname{rank}(A) + \lim_{n\to\infty} a_n",
            r"\left\langle x,y \right\rangle + \bigl( x \bigr)",
            r"\begin{cases}x & x>0 \\ 0 & \text{otherwise}\end{cases}",
            r"\begin{align*}a &= b \\ c &= d\end{align*}",
            r"\hat x + \vec v + \ddot y + \overline{AB} + \underbrace{x+y}_{z}",
            r"\binom{n}{k} + \dbinom{m}{k}",
        ];
        for latex in samples.into_iter().map(str::to_owned).chain(
            MATRICES
                .iter()
                .map(|env| format!(r"\begin{{{env}}}1&2\\3&4\end{{{env}}}")),
        ) {
            let math = to_typst(&latex, true);
            assert!(
                math.starts_with("$ ") && math.ends_with(" $"),
                "{latex}: {math}"
            );
            document.push_str(&format!("\n\n{math}"));
        }
        assert_eq!(to_typst("x", false), "$x$");
        let inline = to_typst(r"\frac{a}{b}", false);
        assert!(
            inline.starts_with("$frac(") && inline.ends_with(")$"),
            "{inline}"
        );
        document.push_str(&format!("\n\nBefore {inline} after."));
        super::super::compile(document).unwrap();
    }

    #[test]
    fn unsupported_malformed_and_active_input_is_literal() {
        let mut document = PRELUDE.to_owned();
        for latex in [
            r"\unknown{x}",
            r"\frac{1}",
            r"\sqrt[3]",
            r"\frac{x}{",
            r"\hspace{1cm}",
            r"\begin{tabular}{l}x\end{tabular}",
            r"\includegraphics",
            r"\label",
            r#"\iftypst$#panic("injected")$\fi"#,
            r"\iftypst std.eval(1)\fi",
            r"\newcommand{\foo}{\iftypst x\fi}\foo",
            r"\DeclareRobustCommand{\f}{\f}\f",
            r"\text{\footnote{injected}}",
            "\\unknown{\"\\\n} #panic(\"injected\")",
        ] {
            for display in [true, false] {
                let actual = to_typst(latex, display);
                assert_eq!(
                    actual,
                    format!(
                        "#raw({}{})",
                        if display { "block: true, " } else { "" },
                        string_literal(latex)
                    ),
                    "{latex}"
                );
                document.push_str(&format!("\n\n{actual}"));
            }
        }
        super::super::compile(document).unwrap();
    }

    #[test]
    fn output_guard_rejects_active_math_even_without_passthrough_filter() {
        for code in [
            r#"#panic("oops")"#,
            r#"std.eval("1")"#,
            "#textmath[#include \"x\"];",
            "#textmath[<target>];",
            "pmatrix(..std)",
            "frac(1,2,3)",
            "arrow.invalidmodifier",
        ] {
            let root = typst::syntax::parse_math(code);
            assert!(root.diagnosis().errors || !safe_math(&root), "{code}");
        }
    }
}
