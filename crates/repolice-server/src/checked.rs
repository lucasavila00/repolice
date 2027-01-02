//! The answers of the tool `reports`: the packages of a repository that have open checked reports, and then the reports of one
//! package, in parts that an AI can read.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use crate::answer::Failure;
use crate::checks::Report;
use crate::reports::{LEVELS, Level, Sum, Verdict};

/// The most bytes of the reports in a part. A larger report is a part of its own.
const MOST: usize = 40_000;

/// The reports of a package.
#[derive(Default)]
struct Package<'a> {
    open: i64,
    /// Of each level, and at the end those whose level is not known yet.
    levels: [i64; 4],
    rules: BTreeMap<&'a str, i64>,
    waiting: i64,
}

/// The place of a level in `Package::levels`, and its name.
const PLACES: [(Option<Level>, &str); 4] = [
    (Some(Level::User), "user"),
    (Some(Level::Conflict), "conflict"),
    (Some(Level::Later), "later"),
    (None, "not known yet"),
];

/// A line for each package with open reports: the one with the most of the first level is first.
pub fn overview(repository: &str, sums: &[Sum]) -> String {
    let mut packages = BTreeMap::<&str, Package>::new();
    for Sum { package, rule, verdict, level, count, .. } in sums {
        let package = packages.entry(package).or_default();
        match verdict {
            Verdict::Right => {
                package.open += count;
                for (place, _) in
                    package.levels.iter_mut().zip(PLACES).filter(|(_, of)| of.0 == *level)
                {
                    *place += count;
                }
                *package.rules.entry(rule).or_default() += count;
            }
            Verdict::Initial => package.waiting += count,
            Verdict::Wrong | Verdict::Closed => {}
        }
    }
    let waiting: i64 = packages.values().map(|package| package.waiting).sum();
    let mut packages: Vec<_> =
        packages.into_iter().filter(|(_, package)| package.open > 0).collect();
    packages.sort_by_key(|(_, package)| Reverse(package.levels));
    let Some((first, _)) = packages.first() else {
        return format!(
            "No checked report of {repository} is open. {waiting} reports wait for a review."
        );
    };
    let open: i64 = packages.iter().map(|(_, package)| package.open).sum();
    let mut text = format!(
        "{repository}: {open} checked reports are open, in {} packages. {waiting} reports wait for a review.\n\
         The most important ones are first. Their levels: {LEVELS}\n\n",
        packages.len()
    );
    for (name, Package { open, levels, rules, waiting }) in &packages {
        let mut rules: Vec<_> = rules.iter().collect();
        rules.sort_by_key(|(_, count)| -**count);
        let rules = rules.iter().map(|(rule, count)| format!("{rule} {count}"));
        let levels = PLACES.iter().zip(levels).filter(|(_, count)| **count > 0);
        let levels = levels.map(|((_, level), count)| format!("{level} {count}"));
        text += &format!(
            "{name}: {open} open: {} ({})",
            levels.collect::<Vec<_>>().join(", "),
            rules.collect::<Vec<_>>().join(", ")
        );
        if *waiting > 0 {
            text += &format!(", {waiting} wait for a review");
        }
        text += "\n";
    }
    text += &format!(
        "\nTo read the reports of one package, call reports again with its name in `package`, such as `{first}`."
    );
    text
}

/// A report, without what is the same in each one of its package.
#[derive(Serialize)]
struct Item<'a> {
    id: i64,
    level: Option<Level>,
    rule: &'a str,
    file: &'a str,
    code: &'a str,
    sentence: &'a str,
    fact: &'a str,
    why: Option<&'a str>,
}

/// The part `page` of the open reports of a package, or why there is no such part. The first one is 1.
pub fn part(
    package: &str,
    reports: &[Report],
    waiting: i64,
    page: usize,
) -> Result<Result<String, String>, Failure> {
    if reports.is_empty() {
        return Ok(Ok(format!(
            "No checked report of the package {package} is open. {waiting} reports of it wait for a review. To see the packages \
             that have open reports, call reports with no `package`."
        )));
    }
    let mut parts: Vec<Vec<String>> = Vec::new();
    let mut size = 0;
    for Report { id, rule, file, code, sentence, fact, why, level, .. } in reports {
        let why = why.as_deref();
        let text = serde_json::to_string_pretty(&Item {
            id: *id,
            level: *level,
            rule,
            file,
            code,
            sentence,
            fact,
            why,
        })?;
        size += text.len();
        match parts.last_mut() {
            Some(part) if size <= MOST => part.push(text),
            _ => {
                size = text.len();
                parts.push(vec![text]);
            }
        }
    }
    let (count, all) = (reports.len(), parts.len());
    let Some(part) = page.checked_sub(1).and_then(|at| parts.get(at)) else {
        return Ok(Err(format!(
            "There is no part {page}: the {count} open reports of the package {package} have {all} parts, and the first one is 1."
        )));
    };
    let next = if page < all {
        format!(
            "For the next part, call reports again with the same `package` and with `page` {}.",
            page + 1
        )
    } else {
        "No part comes after this one.".to_owned()
    };
    Ok(Ok(format!(
        "{package}: {count} checked reports are open, and {waiting} reports wait for a review. This is part {page} of {all}, with {} \
         reports. {next} The most important ones are first. Their levels: {LEVELS}\n[\n{}\n]",
        part.len(),
        part.join(",\n")
    )))
}
