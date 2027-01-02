//! Which part of a package is tests. What this file does not recognise counts as the product: one look too many is better than a
//! change of the product with no look.
use std::ops::Range;
use std::path::{Component, Path};

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Attribute, ImplItemFn, Item, Meta, Token};

/// If a file is a test. `path` is from the folder of its package.
pub fn is_test(path: &str) -> bool {
    let path = Path::new(path);
    let is_folder = |part: Component<'_>| {
        ["test", "tests", "__tests__"].iter().any(|name| part.as_os_str() == *name)
    };
    let file = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    path.parent().is_some_and(|folder| folder.components().any(is_folder))
        || file == "tests.rs"
        || file.contains(".test.")
        || file.contains(".spec.")
}

/// The text of a Rust file without its inline tests. `None`: it has none, or it is no Rust that we can read.
pub fn without_tests(text: &str) -> Option<String> {
    // Most files have none, and to parse is slow.
    if !text.contains("cfg(") {
        return None;
    }
    let mut tests = Tests(vec![]);
    tests.visit_file(&syn::parse_file(text).ok()?);
    if tests.0.is_empty() {
        return None;
    }
    let (mut product, mut from) = (String::new(), 0);
    for Range { start, end } in tests.0 {
        // The empty lines before a test go with it: a file is the same before its first test comes.
        product += text.get(from..start)?.trim_end();
        from = end;
    }
    Some(product + text.get(from..)?)
}

/// The places of the inline tests in the text, in its order.
struct Tests(Vec<Range<usize>>);

impl Tests {
    fn add(&mut self, item: Span) {
        self.0.push(item.byte_range());
    }
}

impl<'ast> Visit<'ast> for Tests {
    fn visit_item(&mut self, item: &'ast Item) {
        let attributes = match item {
            Item::Const(item) => &item.attrs,
            Item::Enum(item) => &item.attrs,
            Item::Fn(item) => &item.attrs,
            Item::Impl(item) => &item.attrs,
            Item::Macro(item) => &item.attrs,
            Item::Mod(item) => &item.attrs,
            Item::Static(item) => &item.attrs,
            Item::Struct(item) => &item.attrs,
            Item::Trait(item) => &item.attrs,
            Item::Type(item) => &item.attrs,
            Item::Use(item) => &item.attrs,
            _ => return,
        };
        if is_only_for_tests(attributes) {
            self.add(item.span());
        } else {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if is_only_for_tests(&item.attrs) {
            self.add(item.span());
        } else {
            visit::visit_impl_item_fn(self, item);
        }
    }
}

/// `#[cfg(test)]`, or `#[cfg(all(test, …))]`.
fn is_only_for_tests(attributes: &[Attribute]) -> bool {
    let needs_test = |meta: Meta| match meta {
        Meta::Path(path) => path.is_ident("test"),
        Meta::List(list) if list.path.is_ident("all") => list
            .parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|all| all.iter().any(|one| one.path().is_ident("test"))),
        _ => false,
    };
    attributes
        .iter()
        .filter(|one| one.path().is_ident("cfg"))
        .any(|one| one.parse_args::<Meta>().is_ok_and(needs_test))
}

#[cfg(test)]
mod tests {
    use super::{is_test, without_tests};

    #[test]
    fn a_test_file_has_a_name_or_a_folder_of_tests() {
        for path in [
            "tests/a.rs",
            "src/test/data.json",
            "src/tests.rs",
            "src/a.test.ts",
            "a/__tests__/b.ts",
            "b.spec.tsx",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in
            ["src/a.rs", "src/latest/a.rs", "src/test.rs", "tests", "src/contest.ts", "README.md"]
        {
            assert!(!is_test(path), "{path}");
        }
    }

    #[test]
    fn an_inline_test_is_no_product() {
        let product = "//! A list.\n\nfn first() {}\n";
        for test in [
            "\n#[cfg(test)]\nmod tests;\n",
            "\n/// A helper.\n#[cfg(test)]\n#[allow(unused)]\npub(crate) fn help() -> char {\n    '}'\n}\n",
            "\n#[cfg(all(test, unix))]\nmod tests {\n    const A: &str = r#\"}\"#; // }\n}\n",
        ] {
            assert_eq!(without_tests(&format!("{product}{test}")).as_deref(), Some(product));
        }
        let within = "struct A;\n\nimpl A {\n    fn a() {}\n\n    #[cfg(test)]\n    fn b() {}\n}\n";
        assert_eq!(
            without_tests(within).as_deref(),
            Some("struct A;\n\nimpl A {\n    fn a() {}\n}\n")
        );
        // In doubt, it is the product.
        for text in [
            product,
            "#[cfg(any(test, unix))]\nfn a() {}\n",
            "#[cfg(not(test))]\nfn a() {}\n",
            "#[cfg(feature = \"test\")]\nfn a() {}\n",
            "struct A {\n    #[cfg(test)]\n    a: u8,\n}\n",
            "#[cfg(test)]\nmod tests {\n",
        ] {
            assert_eq!(without_tests(text), None, "{text}");
        }
    }
}
