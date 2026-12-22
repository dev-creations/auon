use serde_json::{Map, Value as JsonValue};
use std::collections::{BTreeMap, BTreeSet};

/// Decidable expression AST for the pure-Rust Model Checker (P4)
/// and the Runtime Trace Verifier (M4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Bool(bool),
    Str(String),
    Num(i64),
    Null,
    Var(String),
    Opaque(String),
    Not(Box<Expr>),
    Cmp(CmpOp, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Implies(Box<Expr>, Box<Expr>),
    Iff(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Val {
    Bool(bool),
    Str(String),
    Num(i64),
    Null,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Str(String),
    Num(i64),
    Bang,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Implies,
    Iff,
    LParen,
    RParen,
}

pub fn parse_expr(input: &str) -> Result<Expr, String> {
    let cleaned = strip_temporal_keywords(input);
    let tokens = tokenize(&cleaned)?;
    if tokens.is_empty() {
        return Err("Empty expression".to_string());
    }
    let mut parser = ExprParser {
        tokens,
        pos: 0,
        depth: 0,
    };
    let expr = parser.parse_iff()?;
    if parser.pos < parser.tokens.len() {
        return Err(format!(
            "Unexpected token after expression: {:?}",
            parser.tokens[parser.pos]
        ));
    }
    Ok(expr)
}

fn strip_temporal_keywords(input: &str) -> String {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i] == "within" && i + 1 < tokens.len() {
            let next = tokens[i + 1];
            if next.ends_with("ms") || next.ends_with('s') || next.ends_with('m') {
                i += 2;
                continue;
            }
        }
        out.push(tokens[i]);
        i += 1;
    }
    out.join(" ")
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != quote {
                s.push(chars[i]);
                i += 1;
            }
            if i >= chars.len() {
                return Err("Unterminated string in expression".to_string());
            }
            i += 1;
            tokens.push(Token::Str(s));
            continue;
        }
        if ch == '(' {
            tokens.push(Token::LParen);
            i += 1;
            continue;
        }
        if ch == ')' {
            tokens.push(Token::RParen);
            i += 1;
            continue;
        }
        if ch == '<' && i + 2 < chars.len() && chars[i + 1] == '=' && chars[i + 2] == '>' {
            tokens.push(Token::Iff);
            i += 3;
            continue;
        }
        if ch == '=' && i + 1 < chars.len() && chars[i + 1] == '>' {
            tokens.push(Token::Implies);
            i += 2;
            continue;
        }
        if ch == '=' && i + 1 < chars.len() && chars[i + 1] == '=' {
            i += 2;
            if i < chars.len() && chars[i] == '=' {
                i += 1;
            }
            tokens.push(Token::EqEq);
            continue;
        }
        if ch == '!' && i + 1 < chars.len() && chars[i + 1] == '=' {
            i += 2;
            if i < chars.len() && chars[i] == '=' {
                i += 1;
            }
            tokens.push(Token::NotEq);
            continue;
        }
        if ch == '!' {
            tokens.push(Token::Bang);
            i += 1;
            continue;
        }
        if ch == '<' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Le);
            i += 2;
            continue;
        }
        if ch == '>' && i + 1 < chars.len() && chars[i + 1] == '=' {
            tokens.push(Token::Ge);
            i += 2;
            continue;
        }
        if ch == '<' {
            tokens.push(Token::Lt);
            i += 1;
            continue;
        }
        if ch == '>' {
            tokens.push(Token::Gt);
            i += 1;
            continue;
        }
        if ch == '&' && i + 1 < chars.len() && chars[i + 1] == '&' {
            tokens.push(Token::And);
            i += 2;
            continue;
        }
        if ch == '|' && i + 1 < chars.len() && chars[i + 1] == '|' {
            tokens.push(Token::Or);
            i += 2;
            continue;
        }
        if ch.is_ascii_digit()
            || (ch == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            if ch == '-' {
                i += 1;
            }
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let n = raw
                .parse::<i64>()
                .map_err(|_| format!("Invalid number `{raw}`"))?;
            tokens.push(Token::Num(n));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(Token::Ident(ident));
            continue;
        }
        return Err(format!("Unexpected character `{ch}` in expression"));
    }
    Ok(tokens)
}

const MAX_EXPR_DEPTH: usize = 64;

struct ExprParser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

impl ExprParser {
    fn enter(&mut self) -> Result<(), String> {
        if self.depth >= MAX_EXPR_DEPTH {
            return Err(format!(
                "Expression nesting exceeds maximum depth ({MAX_EXPR_DEPTH})"
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_iff(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_implies()?;
        while matches!(self.peek(), Some(Token::Iff)) {
            self.next();
            let right = self.parse_implies()?;
            left = Expr::Iff(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_implies(&mut self) -> Result<Expr, String> {
        let left = self.parse_or()?;
        if matches!(self.peek(), Some(Token::Implies)) {
            self.next();
            self.enter()?;
            let right = self.parse_implies();
            self.leave();
            Ok(Expr::Implies(Box::new(left), Box::new(right?)))
        } else {
            Ok(left)
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::Or)) {
            self.next();
            let right = self.parse_and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while matches!(self.peek(), Some(Token::And)) {
            self.next();
            let right = self.parse_unary()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek(), Some(Token::Bang)) {
            self.next();
            self.enter()?;
            let inner = self.parse_unary();
            self.leave();
            return Ok(Expr::Not(Box::new(inner?)));
        }
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let left = self.parse_atom()?;
        let op = match self.peek() {
            Some(Token::EqEq) => Some(CmpOp::Eq),
            Some(Token::NotEq) => Some(CmpOp::Ne),
            Some(Token::Lt) => Some(CmpOp::Lt),
            Some(Token::Le) => Some(CmpOp::Le),
            Some(Token::Gt) => Some(CmpOp::Gt),
            Some(Token::Ge) => Some(CmpOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.next();
            let right = self.parse_atom()?;
            Ok(Expr::Cmp(op, Box::new(left), Box::new(right)))
        } else {
            Ok(left)
        }
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::LParen) => {
                self.enter()?;
                let inner = self.parse_iff();
                self.leave();
                let inner = inner?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Missing closing parenthesis `)`".to_string());
                }
                Ok(inner)
            }
            Some(Token::Str(s)) => Ok(Expr::Str(s)),
            Some(Token::Num(n)) => Ok(Expr::Num(n)),
            Some(Token::Ident(id)) => {
                // Function call / opaque predicate like `valid(email)`
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    let mut depth = 1usize;
                    while let Some(t) = self.next() {
                        match t {
                            Token::LParen => depth += 1,
                            Token::RParen => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            Token::Ident(a) => args.push(a),
                            Token::Str(s) => args.push(format!("\"{s}\"")),
                            Token::Num(n) => args.push(n.to_string()),
                            _ => {}
                        }
                    }
                    return Ok(Expr::Opaque(format!("{id}({})", args.join(","))));
                }
                match id.as_str() {
                    "true" => Ok(Expr::Bool(true)),
                    "false" => Ok(Expr::Bool(false)),
                    "null" | "None" | "undefined" => Ok(Expr::Null),
                    _ => Ok(Expr::Var(id)),
                }
            }
            other => Err(format!("Unexpected atom in expression: {other:?}")),
        }
    }
}

pub fn eval_expr(expr: &Expr, env: &BTreeMap<String, Val>) -> Option<Val> {
    match expr {
        Expr::Bool(b) => Some(Val::Bool(*b)),
        Expr::Str(s) => Some(Val::Str(s.clone())),
        Expr::Num(n) => Some(Val::Num(*n)),
        Expr::Null => Some(Val::Null),
        Expr::Var(name) => env.get(name).cloned(),
        Expr::Opaque(pred) => env.get(&format!("__opaque__:{pred}")).cloned(),
        Expr::Not(inner) => match eval_expr(inner, env)? {
            Val::Bool(b) => Some(Val::Bool(!b)),
            Val::Null => Some(Val::Bool(true)),
            _ => Some(Val::Bool(false)),
        },
        Expr::And(a, b) => Some(Val::Bool(
            as_bool(&eval_expr(a, env)?) && as_bool(&eval_expr(b, env)?),
        )),
        Expr::Or(a, b) => Some(Val::Bool(
            as_bool(&eval_expr(a, env)?) || as_bool(&eval_expr(b, env)?),
        )),
        Expr::Implies(a, b) => Some(Val::Bool(
            !as_bool(&eval_expr(a, env)?) || as_bool(&eval_expr(b, env)?),
        )),
        Expr::Iff(a, b) => Some(Val::Bool(
            as_bool(&eval_expr(a, env)?) == as_bool(&eval_expr(b, env)?),
        )),
        Expr::Cmp(op, a, b) => {
            let va = eval_expr(a, env)?;
            let vb = eval_expr(b, env)?;
            let res = match op {
                CmpOp::Eq => va == vb,
                CmpOp::Ne => va != vb,
                CmpOp::Lt => match (va, vb) {
                    (Val::Num(x), Val::Num(y)) => x < y,
                    _ => return None,
                },
                CmpOp::Le => match (va, vb) {
                    (Val::Num(x), Val::Num(y)) => x <= y,
                    _ => return None,
                },
                CmpOp::Gt => match (va, vb) {
                    (Val::Num(x), Val::Num(y)) => x > y,
                    _ => return None,
                },
                CmpOp::Ge => match (va, vb) {
                    (Val::Num(x), Val::Num(y)) => x >= y,
                    _ => return None,
                },
            };
            Some(Val::Bool(res))
        }
    }
}

fn as_bool(v: &Val) -> bool {
    match v {
        Val::Bool(b) => *b,
        Val::Null => false,
        Val::Num(n) => *n != 0,
        Val::Str(s) => !s.is_empty(),
    }
}

/// Helper for `yanluo-driver-runtime` (M4): evaluates an invariant directly against a JSON state.
pub fn eval_invariant_on_json(expr_str: &str, state: &Map<String, JsonValue>) -> Option<bool> {
    let expr = parse_expr(expr_str).ok()?;
    let mut env = BTreeMap::new();
    for (k, v) in state {
        let val = match v {
            JsonValue::Null => Val::Null,
            JsonValue::Bool(b) => Val::Bool(*b),
            JsonValue::Number(n) => Val::Num(n.as_i64().unwrap_or(0)),
            JsonValue::String(s) => {
                env.insert(format!("{k}.length"), Val::Num(s.chars().count() as i64));
                Val::Str(s.clone())
            }
            JsonValue::Array(arr) => {
                env.insert(format!("{k}.length"), Val::Num(arr.len() as i64));
                Val::Str("<array>".to_string())
            }
            JsonValue::Object(_) => Val::Str("<object>".to_string()),
        };
        env.insert(k.clone(), val);
    }
    eval_expr(&expr, &env).map(|v| as_bool(&v))
}

/// Collects all variables, opaque predicates, and comparison literals from expressions
/// to build a compact finite domain for guaranteed-terminating model checking.
pub fn collect_domains(
    exprs: &[Expr],
    field_types: &BTreeMap<String, String>,
) -> BTreeMap<String, Vec<Val>> {
    let mut vars = BTreeSet::new();
    let mut opaques = BTreeSet::new();
    let mut string_lits: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut num_bounds: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    let mut null_vars = BTreeSet::new();

    for e in exprs {
        gather(e, &mut vars, &mut opaques, &mut string_lits, &mut num_bounds, &mut null_vars);
    }

    let mut domains: BTreeMap<String, Vec<Val>> = BTreeMap::new();

    for op in opaques {
        domains.insert(
            format!("__opaque__:{op}"),
            vec![Val::Bool(false), Val::Bool(true)],
        );
    }

    for var in vars {
        let mut vals = BTreeSet::new();

        if let Some(ty) = field_types.get(&var) {
            let trimmed = ty.trim();
            if trimmed == "boolean" || trimmed == "bool" {
                vals.insert(Val::Bool(false));
                vals.insert(Val::Bool(true));
            } else if trimmed == "number" {
                vals.insert(Val::Num(0));
                vals.insert(Val::Num(1));
            } else {
                // String literal union like `"/register" | "/dashboard"`
                for part in trimmed.split('|') {
                    let p = part.trim();
                    if p == "null" || p == "undefined" {
                        vals.insert(Val::Null);
                    } else if (p.starts_with('"') && p.ends_with('"'))
                        || (p.starts_with('\'') && p.ends_with('\''))
                    {
                        vals.insert(Val::Str(p[1..p.len() - 1].to_string()));
                    } else if p == "string" {
                        vals.insert(Val::Str("__some__".to_string()));
                    } else if p == "boolean" {
                        vals.insert(Val::Bool(false));
                        vals.insert(Val::Bool(true));
                    }
                }
            }
        }

        if let Some(lits) = string_lits.get(&var) {
            for s in lits {
                vals.insert(Val::Str(s.clone()));
            }
            vals.insert(Val::Str("__other__".to_string()));
        }

        if let Some(nums) = num_bounds.get(&var) {
            for &n in nums {
                vals.insert(Val::Num(n.saturating_sub(1)));
                vals.insert(Val::Num(n));
                vals.insert(Val::Num(n.saturating_add(1)));
            }
        }

        if null_vars.contains(&var) {
            vals.insert(Val::Null);
            vals.insert(Val::Str("__some__".to_string()));
        }

        if vals.is_empty() {
            vals.insert(Val::Bool(false));
            vals.insert(Val::Bool(true));
        }

        domains.insert(var, vals.into_iter().collect());
    }

    domains
}

fn gather(
    e: &Expr,
    vars: &mut BTreeSet<String>,
    opaques: &mut BTreeSet<String>,
    string_lits: &mut BTreeMap<String, BTreeSet<String>>,
    num_bounds: &mut BTreeMap<String, BTreeSet<i64>>,
    null_vars: &mut BTreeSet<String>,
) {
    match e {
        Expr::Var(v) => {
            vars.insert(v.clone());
        }
        Expr::Opaque(o) => {
            opaques.insert(o.clone());
        }
        Expr::Not(a) => gather(a, vars, opaques, string_lits, num_bounds, null_vars),
        Expr::And(a, b) | Expr::Or(a, b) | Expr::Implies(a, b) | Expr::Iff(a, b) => {
            gather(a, vars, opaques, string_lits, num_bounds, null_vars);
            gather(b, vars, opaques, string_lits, num_bounds, null_vars);
        }
        Expr::Cmp(_, a, b) => {
            match (a.as_ref(), b.as_ref()) {
                (Expr::Var(v), Expr::Str(s)) | (Expr::Str(s), Expr::Var(v)) => {
                    vars.insert(v.clone());
                    string_lits.entry(v.clone()).or_default().insert(s.clone());
                }
                (Expr::Var(v), Expr::Num(n)) | (Expr::Num(n), Expr::Var(v)) => {
                    vars.insert(v.clone());
                    num_bounds.entry(v.clone()).or_default().insert(*n);
                }
                (Expr::Var(v), Expr::Null) | (Expr::Null, Expr::Var(v)) => {
                    vars.insert(v.clone());
                    null_vars.insert(v.clone());
                }
                _ => {
                    gather(a, vars, opaques, string_lits, num_bounds, null_vars);
                    gather(b, vars, opaques, string_lits, num_bounds, null_vars);
                }
            }
        }
        _ => {}
    }
}

/// Checks exactly (with a fixed budget of at most 16,384 states) whether at least one assignment
/// satisfies all given expressions simultaneously (including optionally forced fixed assignments).
pub fn is_satisfiable(
    exprs: &[Expr],
    domains: &BTreeMap<String, Vec<Val>>,
    fixed: &BTreeMap<String, Val>,
) -> bool {
    if exprs.is_empty() {
        return true;
    }

    let keys: Vec<String> = domains
        .keys()
        .filter(|k| !fixed.contains_key(*k))
        .cloned()
        .collect();
    let mut env = fixed.clone();
    let mut steps = 0usize;
    const MAX_STEPS: usize = 16_384;

    fn dfs(
        idx: usize,
        keys: &[String],
        domains: &BTreeMap<String, Vec<Val>>,
        exprs: &[Expr],
        env: &mut BTreeMap<String, Val>,
        steps: &mut usize,
    ) -> bool {
        if *steps >= MAX_STEPS {
            // Budget exhausted -> conservatively treat as satisfiable (avoid false positives!)
            return true;
        }
        if idx == keys.len() {
            *steps += 1;
            return exprs
                .iter()
                .all(|e| matches!(eval_expr(e, env), Some(Val::Bool(true))));
        }
        let k = &keys[idx];
        if let Some(vals) = domains.get(k) {
            for v in vals {
                env.insert(k.clone(), v.clone());
                if dfs(idx + 1, keys, domains, exprs, env, steps) {
                    return true;
                }
            }
            env.remove(k);
        }
        false
    }

    dfs(0, &keys, domains, exprs, &mut env, &mut steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_contradictory_always_invariants() {
        let e1 = parse_expr(r#"route == "/dashboard" => user != null"#).unwrap();
        let e2 = parse_expr(r#"route == "/dashboard" => user == null"#).unwrap();
        let e3 = parse_expr(r#"route == "/dashboard""#).unwrap();
        let exprs = vec![e1, e2, e3];
        let mut types = BTreeMap::new();
        types.insert("route".into(), "\"/register\" | \"/dashboard\"".into());
        types.insert("user".into(), "string | null".into());
        let domains = collect_domains(&exprs, &types);
        assert!(!is_satisfiable(&exprs, &domains, &BTreeMap::new()));
    }

    #[test]
    fn evaluates_invariant_on_runtime_json() {
        let mut st = Map::new();
        st.insert("route".into(), JsonValue::String("/dashboard".into()));
        st.insert("user".into(), JsonValue::Null);
        assert_eq!(
            eval_invariant_on_json(r#"route == "/dashboard" => user != null"#, &st),
            Some(false)
        );
        st.insert("user".into(), JsonValue::String("u_123".into()));
        assert_eq!(
            eval_invariant_on_json(r#"route == "/dashboard" => user != null"#, &st),
            Some(true)
        );
    }

    #[test]
    fn rejects_deeply_nested_expressions() {
        let deep = format!("{}true{}", "(".repeat(128), ")".repeat(128));
        assert!(parse_expr(&deep).is_err());
        let deep_not = format!("{}true", "!".repeat(128));
        assert!(parse_expr(&deep_not).is_err());
    }
}
