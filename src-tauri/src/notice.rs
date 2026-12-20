//! Embed the repository notices so the login screen and CLI work offline.
pub const TERMS: &str = "https://terms.alicdn.com/legal-agreement/terms/b_end_product_protocol/20230516173016165/20230516173016165.html";
pub const OFFICIAL: &str = "https://pan.quark.cn/";

pub fn text(language: &str) -> &'static str {
    match language {
        "en" => include_str!("../../DISCLAIMER.en.md"),
        _ => include_str!("../../DISCLAIMER.md"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_offline_notices_identify_the_service_and_distinguish_the_license() {
        for lang in ["zh", "en"] {
            let (body, links) = text(lang).split_once("\n---\n").unwrap();
            assert!(body.contains("Ubuntu") && body.contains("MIT"));
            assert!(body.contains(if lang == "en" {
                "free of charge"
            } else {
                "无偿"
            }));
            assert!(body.contains(if lang == "en" {
                "written permission"
            } else {
                "书面许可"
            }));
            assert!(links.contains(TERMS) && links.contains(OFFICIAL));
            assert!(!body.contains(['<', '>']));
        }
    }
}
