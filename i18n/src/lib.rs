//! Resolve literal UI strings at compile time. Rust checks both versions of
//! every format string. Values such as file names and OCR text are never keys.
use proc_macro::TokenStream;
use quote::quote;
use std::{collections::HashMap, sync::LazyLock};
use syn::{LitStr, parse_macro_input};

static EN: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let mut translations = HashMap::new();
    for line in include_str!("../en.tsv").lines().filter(|s| !s.is_empty()) {
        let (key, value) = line
            .split_once('\t')
            .expect("expected Chinese and English separated by a tab");
        assert!(
            !value.trim().is_empty() && translations.insert(key, value).is_none(),
            "invalid translation for {key}"
        );
    }
    translations
});

fn english(source: &LitStr) -> LitStr {
    let key = source.value().replace('\n', "\\n");
    let value = EN
        .get(key.as_str())
        .unwrap_or_else(|| panic!("missing English translation for {key}"));
    LitStr::new(&value.replace("\\n", "\n"), source.span())
}

#[proc_macro]
pub fn tr(input: TokenStream) -> TokenStream {
    let zh = parse_macro_input!(input as LitStr);
    let en = english(&zh);
    quote! { if ::pico::i18n::english() { #en } else { #zh } }.into()
}

/// The static search index keeps its Chinese keys for saved favorites.
#[proc_macro]
pub fn en(input: TokenStream) -> TokenStream {
    let zh = parse_macro_input!(input as LitStr);
    if zh.value().is_ascii() {
        return quote! {#zh}.into();
    }
    let en = english(&zh);
    quote! { #en }.into()
}

#[proc_macro]
pub fn trf(input: TokenStream) -> TokenStream {
    let mut iter = input.into_iter();
    let literal = TokenStream::from(iter.next().expect("missing format string"));
    let zh = parse_macro_input!(literal as LitStr);
    let en = english(&zh);
    let tail: TokenStream = iter.collect();
    let tail: proc_macro2::TokenStream = tail.into();
    quote! {
        if ::pico::i18n::english() { format!(#en #tail) } else { format!(#zh #tail) }
    }
    .into()
}
