// SPDX-License-Identifier: GPL-3.0-only

//! The derive of `oxiflipper-stays`, which says what it is for. It reads just as much of a type as it needs: its name,
//! its parameters and the types of its fields.

#![forbid(unsafe_code)]

use std::iter::Peekable;

use proc_macro::{Delimiter, Group, Spacing, TokenStream, TokenTree, token_stream::IntoIter};

type Tokens = Peekable<IntoIter>;

#[proc_macro_derive(Stays, attributes(stays))]
pub fn stays(item: TokenStream) -> TokenStream {
    derive(item).unwrap_or_else(|problem| parse(&format!("::core::compile_error!({problem:?});")).collect())
}

fn derive(item: TokenStream) -> Result<TokenStream, &'static str> {
    let mut tokens = item.into_iter().peekable();
    let mut path: TokenStream = parse("Stays").collect();
    let is_enum = loop {
        match tokens.next().ok_or("only a struct or an enum can stay")? {
            TokenTree::Ident(word) if word.to_string() == "enum" => break true,
            TokenTree::Ident(word) if word.to_string() == "struct" => break false,
            TokenTree::Group(attribute) => path = named_path(&attribute).unwrap_or(path),
            _ => {}
        }
    };
    let Some(TokenTree::Ident(name)) = tokens.next() else { return Err("it has no name") };
    let Parameters { declared, named } = parameters(&mut tokens, &path)?;
    let (mut bounds, mut fields) = (TokenStream::new(), Vec::new());
    for token in tokens {
        match token {
            TokenTree::Group(body) if body.delimiter() != Delimiter::Bracket => {
                fields = if is_enum { of_variants(&body) } else { of_fields(&body) };
            }
            TokenTree::Punct(end) if end.as_char() == ';' => {}
            token => bounds.extend([token]),
        }
    }

    let of_it: TokenStream = [TokenTree::Ident(name)].into_iter().chain(named).chain(bounds).collect();
    let mut all: TokenStream = parse("impl").chain(declared.clone()).chain(path.clone()).chain(parse("for")).collect();
    all.extend(of_it.clone().into_iter().chain(parse("{}")));
    // Each field is asked by itself, so the error of the compiler is at the one that does not stay.
    let checks = fields.into_iter().flat_map(|field| parse("stays::<").chain(field).chain(parse(">();")));
    // In an `impl`, because a field may be as long as `Self::LENGTH`.
    let check = parse("#[allow(dead_code)] fn fields_stay()").chain([in_braces(checks.collect())]);
    let check = parse("impl").chain(declared).chain(of_it).chain([in_braces(check.collect())]);
    let asks = parse("fn stays<Field: ?Sized +").chain(path).chain(parse(">() {}"));
    all.extend(parse("const _: () =").chain([in_braces(asks.chain(check).collect())]).chain(parse(";")));
    Ok(all)
}

/// What `#[stays(path::to::Stays)]` says.
fn named_path(attribute: &Group) -> Option<TokenStream> {
    let mut tokens = attribute.stream().into_iter();
    match (tokens.next()?, tokens.next()?) {
        (TokenTree::Ident(name), TokenTree::Group(path)) if name.to_string() == "stays" => Some(path.stream()),
        _ => None,
    }
}

/// `<T: Stays, const N: usize>`, and `<T, N>`.
#[derive(Default)]
struct Parameters {
    declared: TokenStream,
    named: TokenStream,
}

fn parameters(tokens: &mut Tokens, path: &TokenStream) -> Result<Parameters, &'static str> {
    if tokens.next_if(|token| is(token, "<")).is_none() {
        return Ok(Parameters::default());
    }
    let (mut declared, mut named) = (Vec::new(), Vec::new());
    for one in split(tokens, true) {
        let mut one: Vec<TokenTree> = one.into_iter().collect();
        // What it is when nobody says is only for the type itself.
        one.truncate(one.iter().position(|token| is(token, "=")).unwrap_or(one.len()));
        match one.first() {
            Some(first) if is(first, "'") => return Err("it borrows something, and that does not stay"),
            Some(first) if is(first, "const") => named.extend(one.get(1).cloned()),
            first => {
                named.extend(first.cloned());
                one.extend(parse(if one.len() > 1 { "+" } else { ":" }).chain(path.clone()));
            }
        }
        named.extend(parse(","));
        declared.extend(one.into_iter().chain(parse(",")));
    }
    let around = |inside: Vec<TokenTree>| parse("<").chain(inside).chain(parse(">")).collect();
    Ok(Parameters { declared: around(declared), named: around(named) })
}

/// What is between the commas, but not those between the `<` and the `>` of a type. With `is_open` it ends at the `>` of
/// what came before.
fn split(tokens: &mut Tokens, is_open: bool) -> Vec<TokenStream> {
    let (mut all, mut one) = (Vec::new(), TokenStream::new());
    let (mut depth, mut is_arrow) = (0, false);
    for token in tokens.by_ref() {
        if let TokenTree::Punct(mark) = &token {
            match mark.as_char() {
                '<' => depth += 1,
                '>' if is_arrow => {}
                '>' if depth == 0 && is_open => break,
                '>' => depth -= 1,
                ',' if depth == 0 => {
                    all.push(std::mem::take(&mut one));
                    continue;
                }
                _ => {}
            }
            is_arrow = mark.as_char() == '-' && mark.spacing() == Spacing::Joint;
        }
        one.extend([token]);
    }
    all.extend((!one.is_empty()).then_some(one));
    all
}

fn of_variants(body: &Group) -> Vec<TokenStream> {
    let variants = split(&mut body.stream().into_iter().peekable(), false);
    let fields = variants.into_iter().filter_map(|variant| {
        variant.into_iter().find_map(|token| match token {
            // The one with brackets is of an attribute.
            TokenTree::Group(fields) if fields.delimiter() != Delimiter::Bracket => Some(of_fields(&fields)),
            _ => None,
        })
    });
    fields.flatten().collect()
}

/// The types of `(A, B)`, or of `{ a: A, b: B }`.
fn of_fields(body: &Group) -> Vec<TokenStream> {
    let is_named = body.delimiter() == Delimiter::Brace;
    let fields = split(&mut body.stream().into_iter().peekable(), false);
    fields.into_iter().map(|field| type_of(field, is_named)).collect()
}

fn type_of(field: TokenStream, is_named: bool) -> TokenStream {
    let mut tokens = field.into_iter().peekable();
    if is_named {
        // What comes before the name has its colons in a group.
        while tokens.next_if(|token| !is(token, ":")).is_some() {}
        return tokens.skip(1).collect();
    }
    while tokens.next_if(|token| is(token, "#") || is(token, "pub") || is_visibility(token)).is_some() {}
    tokens.collect()
}

/// What is left of an attribute or of `pub(crate)`, and not the start of a type such as `(A, B)` or `[A; 2]`.
fn is_visibility(token: &TokenTree) -> bool {
    let TokenTree::Group(group) = token else { return false };
    let words: Vec<String> = group.stream().into_iter().take(2).map(|token| token.to_string()).collect();
    match group.delimiter() {
        Delimiter::Parenthesis => matches!(words.first().map(String::as_str), Some("crate" | "super" | "in")),
        Delimiter::Bracket => words.first().is_some_and(|word| word == "doc" || word == "allow" || word == "default"),
        _ => false,
    }
}

fn is(token: &TokenTree, text: &str) -> bool {
    !matches!(token, TokenTree::Group(_)) && token.to_string() == text
}

fn in_braces(inside: TokenStream) -> TokenTree {
    Group::new(Delimiter::Brace, inside).into()
}

/// Of code that is written in this file, so there is nothing in it that cannot be read.
fn parse(text: &str) -> impl Iterator<Item = TokenTree> + use<> {
    text.parse::<TokenStream>().unwrap_or_default().into_iter()
}
