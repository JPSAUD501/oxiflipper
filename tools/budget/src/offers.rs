// SPDX-License-Identifier: GPL-3.0-only

//! What a crate offers, read from its source: every public function, and every function of a trait that it answers.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, ImplItemFn, Item, ItemFn, ItemImpl, ItemMod, Meta, Signature, Visibility};

use crate::program::{Part, Source};

/// A function that someone outside could call.
pub struct Offer {
    pub name: String,
    pub source: Source,
}

/// `folder` is the crate, from the root of the checkout.
pub fn read(root: &Path, folder: &Path) -> Result<Vec<Offer>, Box<dyn Error>> {
    let mut offers = Vec::new();
    let mut files = vec![folder.join("src/lib.rs")];
    while let Some(file) = files.pop() {
        let text = fs::read_to_string(root.join(&file)).map_err(|error| format!("{}: {error}", file.display()))?;
        let syntax = syn::parse_file(&text).map_err(|error| format!("{}: {error}", file.display()))?;
        let mut reader = Reader { root, file: &file, offers: &mut offers, modules: Vec::new(), is_answer: false };
        reader.visit_file(&syntax);
        files.extend(reader.modules);
    }
    Ok(offers)
}

struct Reader<'a> {
    root: &'a Path,
    file: &'a Path,
    offers: &'a mut Vec<Offer>,
    /// The files of the modules that this one has.
    modules: Vec<PathBuf>,
    /// It is inside of an `impl` for a trait, where nothing says `pub`.
    is_answer: bool,
}

impl Reader<'_> {
    fn offer(&mut self, start: Span, signature: &Signature, body: &Block) {
        let mut add = |part, at: Span| {
            let (file, line) = (self.file.to_string_lossy().into_owned(), at.start().line as u64);
            self.offers.push(Offer { name: signature.ident.to_string(), source: Source { file, line, part } });
        };
        add(Part::Function, start);
        if signature.asyncness.is_some() {
            // For the compiler, the future is a function of its own that starts where the body does.
            add(Part::Future, body.span());
        }
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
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

    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        if let Visibility::Public(public) = &function.vis {
            self.offer(public.span(), &function.sig, &function.block);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        let of = item.trait_.as_ref().and_then(|(_, path, _)| path.segments.last());
        // It is for whoever writes the crate.
        if of.is_none_or(|of| of.ident != "Debug") {
            self.is_answer = of.is_some();
            visit::visit_item_impl(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, function: &'ast ImplItemFn) {
        match &function.vis {
            Visibility::Public(public) => self.offer(public.span(), &function.sig, &function.block),
            _ if self.is_answer => self.offer(function.sig.span(), &function.sig, &function.block),
            _ => {}
        }
    }
}

fn is_for_tests(attribute: &Attribute) -> bool {
    matches!(&attribute.meta, Meta::List(list) if list.path.is_ident("cfg") && list.tokens.to_string() == "test")
}
