// SPDX-License-Identifier: GPL-3.0-only

//! What a crate offers, read from its source: every public function, every function of a trait that it answers, and what
//! a public trait does by itself for whoever does not say otherwise. What a `derive` writes is not looked for.
//!
//! A macro of the crate is read where it is defined, with its names as they stand there. For the compiler too, a function
//! was written in the macro and not where it is used. So one of a macro that is used many times counts as called when
//! one of them is, as a generic one does with one type.

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{Group, Span, TokenStream, TokenTree};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Attribute, Block, File, ImplItemFn, ImplItemMacro, Item, ItemEnum, ItemFn, ItemImpl, ItemMacro, ItemMod,
    ItemStruct, ItemTrait, Macro, Meta, Signature, TraitItem, Type, Visibility,
};

use crate::program::{Part, Source};

#[derive(Default)]
pub struct Offers {
    pub functions: Vec<Offer>,
    /// Macros that could write functions, and that this cannot read.
    pub unread: Vec<Unread>,
}

/// A function that someone outside could call.
pub struct Offer {
    pub name: String,
    /// The macro that writes it, when one does.
    pub by: Option<String>,
    pub source: Source,
}

pub struct Unread {
    pub name: String,
    pub file: String,
    pub line: usize,
}

/// `folder` is the crate, from the root of the checkout.
pub fn read(root: &Path, folder: &Path) -> Result<Offers, Box<dyn Error>> {
    let mut found = Found::default();
    let mut files = vec![folder.join("src/lib.rs")];
    while let Some(file) = files.pop() {
        let text = fs::read_to_string(root.join(&file)).map_err(|error| format!("{}: {error}", file.display()))?;
        let syntax = syn::parse_file(&text).map_err(|error| format!("{}: {error}", file.display()))?;
        let mut reader = Reader { root, file: &file, found: &mut found, modules: Vec::new(), of: None, by: None };
        reader.visit_file(&syntax);
        files.extend(reader.modules);
    }
    Ok(found.offers())
}

/// What is known of a crate while its files are read.
#[derive(Default)]
struct Found {
    /// Each with the type that it is a function of.
    functions: Vec<(Option<String>, Offer)>,
    public: HashSet<String>,
    private: HashSet<String>,
    /// The macros that the crate defines, and where one stands in the place of an item.
    macros: HashSet<String>,
    used: Vec<Unread>,
    unread: Vec<Unread>,
}

impl Found {
    fn offers(self) -> Offers {
        let Self { functions, public, private, macros, used, mut unread } = self;
        // Nobody outside can name a type that is not public. Two can have the same name, and then the public one counts.
        let is_hidden = |of: &str| private.contains(of) && !public.contains(of);
        let functions = functions.into_iter().filter(|(of, _)| !of.as_deref().is_some_and(is_hidden));
        unread.extend(used.into_iter().filter(|used| !macros.contains(&used.name)));
        Offers { functions: functions.map(|(_, offer)| offer).collect(), unread }
    }
}

struct Reader<'a> {
    root: &'a Path,
    file: &'a Path,
    found: &'a mut Found,
    /// The files of the modules that this one has.
    modules: Vec<PathBuf>,
    /// The `impl` that it is inside of.
    of: Option<Impl>,
    /// The macro that it is inside of.
    by: Option<String>,
}

struct Impl {
    of: Option<String>,
    /// It is for a trait, and there nothing says `pub`.
    is_answer: bool,
}

impl Reader<'_> {
    fn offer(&mut self, start: Span, signature: &Signature, body: &Block) {
        let of = self.of.as_ref().and_then(|of| of.of.clone());
        let mut add = |part, at: Span| {
            let (file, line) = (self.file.to_string_lossy().into_owned(), at.start().line as u64);
            let name = signature.ident.to_string();
            let offer = Offer { name, by: self.by.clone(), source: Source { file, line, part } };
            self.found.functions.push((of.clone(), offer));
        };
        add(Part::Function, start);
        if signature.asyncness.is_some() {
            // For the compiler, the future is a function of its own that starts where the body does.
            add(Part::Future, body.span());
        }
    }

    fn saw(&mut self, name: String, visibility: &Visibility) {
        let is_public = matches!(visibility, Visibility::Public(_));
        if is_public { &mut self.found.public } else { &mut self.found.private }.insert(name);
    }

    fn unread(&self, name: String, at: Span) -> Unread {
        Unread { name, file: self.file.to_string_lossy().into_owned(), line: at.start().line }
    }

    /// Reads what a macro called `name` writes, or what is given to it.
    fn read_macro(&mut self, name: &str, tokens: TokenStream) {
        let at = tokens.span();
        let tokens = plain(tokens);
        if !has_function(&tokens) {
            return;
        }
        match syn::parse2::<File>(tokens) {
            Ok(syntax) => {
                let before = self.by.replace(name.to_owned());
                self.visit_file(&syntax);
                self.by = before;
            }
            Err(_) => self.found.unread.push(self.unread(name.to_owned(), at)),
        }
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Const(item) => &item.attrs,
            Item::Enum(item) => &item.attrs,
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Macro(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
            Item::Struct(item) => &item.attrs,
            Item::Trait(item) => &item.attrs,
            // None of these has a function.
            _ => return,
        };
        if !attributes.iter().any(is_for_tests) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_mod(&mut self, module: &'ast ItemMod) {
        if module.content.is_some() {
            return visit::visit_item_mod(self, module);
        }
        let folder = match self.file.file_stem().and_then(|stem| stem.to_str()) {
            Some("lib" | "mod") | None => self.file.with_file_name(""),
            Some(_) => self.file.with_extension(""),
        };
        let file = folder.join(format!("{}.rs", module.ident));
        let is_there = self.root.join(&file).exists();
        self.modules.push(if is_there { file } else { folder.join(module.ident.to_string()).join("mod.rs") });
    }

    fn visit_item_struct(&mut self, item: &'ast ItemStruct) {
        self.saw(item.ident.to_string(), &item.vis);
    }

    fn visit_item_enum(&mut self, item: &'ast ItemEnum) {
        self.saw(item.ident.to_string(), &item.vis);
    }

    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        if let Visibility::Public(public) = &function.vis {
            self.offer(public.span(), &function.sig, &function.block);
        }
    }

    fn visit_item_trait(&mut self, item: &'ast ItemTrait) {
        if !matches!(item.vis, Visibility::Public(_)) {
            return;
        }
        for item in &item.items {
            match item {
                TraitItem::Fn(function) => {
                    if let Some(body) = &function.default {
                        self.offer(function.sig.span(), &function.sig, body);
                    }
                }
                TraitItem::Macro(item) => self.found.unread.push(self.unread(name_of(&item.mac), item.span())),
                _ => {}
            }
        }
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        let answers = item.trait_.as_ref().and_then(|(_, path, _)| path.segments.last());
        // It is for whoever writes the crate.
        if answers.is_some_and(|answers| answers.ident == "Debug") {
            return;
        }
        let of = match &*item.self_ty {
            Type::Path(path) => path.path.segments.last().map(|of| of.ident.to_string()),
            _ => None,
        };
        let before = self.of.replace(Impl { of, is_answer: answers.is_some() });
        visit::visit_item_impl(self, item);
        self.of = before;
    }

    fn visit_impl_item_fn(&mut self, function: &'ast ImplItemFn) {
        let is_answer = self.of.as_ref().is_some_and(|of| of.is_answer);
        match &function.vis {
            Visibility::Public(public) => self.offer(public.span(), &function.sig, &function.block),
            _ if is_answer => self.offer(function.sig.span(), &function.sig, &function.block),
            _ => {}
        }
    }

    fn visit_item_macro(&mut self, item: &'ast ItemMacro) {
        let tokens = item.mac.tokens.clone();
        let Some(name) = &item.ident else {
            let name = name_of(&item.mac);
            self.found.used.push(self.unread(name.clone(), item.span()));
            return self.read_macro(&name, tokens);
        };
        let name = name.to_string();
        // `(what it takes) => { what it writes };`
        let mut is_next = false;
        for token in tokens {
            match token {
                TokenTree::Group(written) if is_next => self.read_macro(&name, written.stream()),
                token => is_next = matches!(token, TokenTree::Punct(mark) if mark.as_char() == '>'),
            }
        }
        self.found.macros.insert(name);
    }

    /// The definition does not say whose functions these are.
    fn visit_impl_item_macro(&mut self, item: &'ast ImplItemMacro) {
        self.found.unread.push(self.unread(name_of(&item.mac), item.span()));
    }
}

fn is_for_tests(attribute: &Attribute) -> bool {
    matches!(&attribute.meta, Meta::List(list) if list.path.is_ident("cfg") && list.tokens.to_string() == "test")
}

fn name_of(used: &Macro) -> String {
    used.path.segments.last().map(|name| name.ident.to_string()).unwrap_or_default()
}

/// What a macro writes, as Rust that can be read: `$name` is `name`, and what repeats is there once. Everything keeps its
/// place in the file.
fn plain(tokens: TokenStream) -> TokenStream {
    let mut plainly = TokenStream::new();
    let mut tokens = tokens.into_iter();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Punct(mark) if mark.as_char() == '$' => match tokens.next() {
                Some(TokenTree::Group(repeated)) => {
                    plainly.extend(plain(repeated.stream()));
                    // After it comes how often, and before that what to put between two.
                    tokens.find(|token| matches!(token, TokenTree::Punct(mark) if "*+?".contains(mark.as_char())));
                }
                name => plainly.extend(name),
            },
            TokenTree::Group(group) => {
                let mut inside = Group::new(group.delimiter(), plain(group.stream()));
                inside.set_span(group.span());
                plainly.extend([TokenTree::Group(inside)]);
            }
            token => plainly.extend([token]),
        }
    }
    plainly
}

/// Whether it writes a function, and not only the type of one.
fn has_function(tokens: &TokenStream) -> bool {
    let mut is_named = false;
    tokens.clone().into_iter().any(|token| match token {
        TokenTree::Group(group) => {
            is_named = false;
            has_function(&group.stream())
        }
        TokenTree::Ident(word) => {
            let has = is_named;
            is_named = word == "fn";
            has
        }
        _ => {
            is_named = false;
            false
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a crate with only this file offers, and the macros in it that cannot be read.
    fn read(text: &str) -> (Vec<String>, Vec<String>) {
        let mut found = Found::default();
        let (root, file) = (Path::new(""), Path::new("src/lib.rs"));
        Reader { root, file, found: &mut found, modules: Vec::new(), of: None, by: None }
            .visit_file(&syn::parse_file(text).expect("it is Rust"));
        let Offers { functions, unread } = found.offers();
        let named = |offer: Offer| format!("{} {}", offer.name, offer.source.line);
        (functions.into_iter().map(named).collect(), unread.into_iter().map(|unread| unread.name).collect())
    }

    #[test]
    fn whatever_can_be_called_from_outside_is_offered_where_the_compiler_says_that_it_is() {
        let (offers, unread) = read(
            "pub trait Shape {
                fn needed(&self);
                #[must_use]
                fn given(&self) -> u8 { 0 }
            }
            trait Own { fn given(&self) {} }
            pub struct Open;
            struct Hidden;
            impl Open {
                pub fn method(&self) {}
                fn inner(&self) {}
            }
            impl Shape for Open { fn needed(&self) {} }
            impl Hidden { pub fn nobody(&self) {} }
            pub async fn waits()
            {}
            #[cfg(test)]
            pub fn only_a_test() {}",
        );
        assert_eq!(offers, ["given 4", "method 10", "needed 13", "waits 15", "waits 16"]);
        assert!(unread.is_empty());
    }

    #[test]
    fn a_function_of_a_macro_is_offered_where_the_macro_has_it_or_the_macro_is_said_to_be_unread() {
        let (offers, unread) = read(
            "macro_rules! kinds {
                ($($(#[$note:meta])* $name:ident = $kind:ident $(| $other:ident)*;)*) => {$(
                    $(#[$note])*
                    pub struct $name;
                    impl Shape for $name {
                        fn fits(&self, kind: Kind) -> bool { matches!(kind, Kind::$kind $(| Kind::$other)*) }
                    }
                    pub fn $name() -> fn() { $crate::free }
                )*};
            }
            macro_rules! picture { ($($row:literal)+) => {{ const ROWS: &[&str] = &[$($row),+]; ROWS }}; }
            macro_rules! open { ($open:vis) => { $open fn free() {} }; }
            kinds! { Text = Text; List = Array | View; }
            open!(pub);
            elsewhere! { Flags }",
        );
        assert_eq!(offers, ["fits 6", "name 8"]);
        assert_eq!(unread, ["open", "elsewhere"]);
    }
}
