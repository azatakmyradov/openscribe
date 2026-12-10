use crate::model::{Guide, SectionBody, Sop};

fn words(q: &str) -> Vec<String> {
    q.split_whitespace().map(str::to_lowercase).collect()
}

fn score(title: &str, body: &str, words: &[String]) -> Option<u32> {
    let (title, body) = (title.to_lowercase(), body.to_lowercase());
    words.iter().try_fold(0, |acc, w| {
        match (title.contains(w.as_str()), body.contains(w.as_str())) {
            (true, _) => Some(acc + 3),
            (false, true) => Some(acc + 1),
            (false, false) => None,
        }
    })
}

fn rank<'a, T>(items: &'a [T], query: &str, text: impl Fn(&T) -> (String, String)) -> Vec<&'a T> {
    let words = words(query);
    if words.is_empty() {
        return items.iter().collect();
    }
    let mut hits: Vec<(u32, usize, &T)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let (title, body) = text(it);
            score(&title, &body, &words).map(|s| (s, i, it))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hits.into_iter().map(|(_, _, it)| it).collect()
}

pub fn guides<'a>(guides: &'a [Guide], query: &str) -> Vec<&'a Guide> {
    rank(guides, query, |g| {
        let mut body = g.description.clone();
        for s in &g.steps {
            body.push('\n');
            body.push_str(&s.text.replace("**", ""));
        }
        body.push('\n');
        body.push_str(&g.tags.join(" "));
        (g.title.clone(), body)
    })
}

pub fn sops<'a>(sops: &'a [Sop], query: &str) -> Vec<&'a Sop> {
    rank(sops, query, |s| {
        let mut body = format!(
            "{} {} {} {}",
            s.code,
            s.owner,
            s.department,
            s.status.label()
        );
        for sec in &s.sections {
            body.push('\n');
            body.push_str(&sec.title);
            if let SectionBody::Text(t) = &sec.body {
                body.push('\n');
                body.push_str(t);
            }
        }
        (s.title.clone(), body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Step, StepKind};

    #[test]
    fn ranks_title_hits_first() {
        let mut a = Guide::new("Export invoices");
        a.steps
            .push(Step::new(StepKind::Action, "Click **Billing**"));
        let mut b = Guide::new("Billing settings");
        b.steps.push(Step::new(StepKind::Action, "Click **Save**"));
        let all = vec![a, b];
        let titles = |q| {
            guides(&all, q)
                .iter()
                .map(|g| g.title.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("billing"), ["Billing settings", "Export invoices"]);
        assert_eq!(titles("BILLING save"), ["Billing settings"]);
        assert_eq!(titles("  "), ["Export invoices", "Billing settings"]);
        assert!(titles("nothing").is_empty());
        let sop = crate::sop::from_template(crate::sop::Template::Standard, "Refunds", &[]);
        assert_eq!(sops(std::slice::from_ref(&sop), "draft scope").len(), 1);
    }
}
