use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use recall_store::study_grading::{GradingInput, Verdict};
use serde::{Deserialize, Serialize};

use crate::{GRADER_VERSION, Ollama};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Dataset {
    version: String,
    labelled_by: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Case {
    id: String,
    domain: Domain,
    kind: Kind,
    input: GradingInput,
    expected: Vec<Verdict>,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Domain {
    Dsa,
    Ddia,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Recall,
    Application,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct Counts {
    answers: usize,
    criteria: usize,
    exact: usize,
    false_passes: usize,
    false_failures: usize,
    abstentions: usize,
    unscored_answers: usize,
}

impl Counts {
    fn record(&mut self, expected: Verdict, actual: Option<Verdict>) {
        self.criteria += 1;
        self.exact += usize::from(Some(expected) == actual);
        self.false_passes += usize::from(expected != Verdict::Met && actual == Some(Verdict::Met));
        self.false_failures += usize::from(
            expected == Verdict::Met
                && matches!(actual, Some(Verdict::Missing | Verdict::Contradicted)),
        );
        self.abstentions += usize::from(matches!(actual, None | Some(Verdict::Uncertain)));
    }
}

pub async fn run(ollama: &Ollama, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let dataset: Dataset = serde_json::from_reader(std::fs::File::open(path)?)?;
    let mut ids = BTreeSet::new();
    if dataset.version.trim().is_empty()
        || dataset.labelled_by.trim().is_empty()
        || dataset.cases.is_empty()
        || dataset.cases.iter().any(|case| {
            case.id.trim().is_empty()
                || !ids.insert(case.id.as_str())
                || !(1..=5).contains(&case.expected.len())
                || case.input.criteria.len() != case.expected.len()
        })
    {
        return Err(
            "Supply unique labelled audit cases with one expected verdict per criterion".into(),
        );
    }
    let mut cases = Vec::new();
    let mut grouped = BTreeMap::<(Domain, Kind), Counts>::new();
    for case in &dataset.cases {
        let feedback = ollama.grade(&case.input).await?;
        let counts = grouped.entry((case.domain, case.kind)).or_default();
        counts.answers += 1;
        counts.unscored_answers += usize::from(feedback.is_none());
        let actual: Vec<_> = feedback.as_ref().map_or_else(
            || vec![None; case.expected.len()],
            |grades| grades.iter().map(|grade| Some(grade.verdict)).collect(),
        );
        for (expected, actual) in case.expected.iter().zip(&actual) {
            counts.record(*expected, *actual);
        }
        cases.push(serde_json::json!({
            "id": case.id, "domain": case.domain, "kind": case.kind,
            "expected": case.expected, "actual": actual, "unscored": feedback.is_none(),
        }));
    }
    let groups: Vec<_> = grouped.into_iter().map(|((domain, kind), counts)|
        serde_json::json!({"domain": domain, "kind": kind, "counts": counts})
    ).collect();
    let report = serde_json::json!({
        "datasetVersion": dataset.version, "labelledBy": dataset.labelled_by,
        "model": ollama.model, "promptVersion": GRADER_VERSION,
        "groups": groups, "cases": cases,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
