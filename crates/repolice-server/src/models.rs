//! Which model can do which kind of task. A person writes each model in the configuration: the answer "nothing found" proves
//! something only when the model is good at the step. A name that is in no list gets no task.

use crate::answer::Failure;
use crate::checks::{KINDS, Kind};
use crate::config::variable;

/// The lists of the configuration, with names from `model_name`. Each one permits exactly its own kind.
pub struct Models {
    pub hint: Vec<String>,
    pub suspect: Vec<String>,
    pub review: Vec<String>,
    pub decide: Vec<String>,
}

impl Models {
    pub fn read() -> Result<Self, Failure> {
        let read = |name: &str| list(name, &variable(name)?);
        Ok(Self {
            hint: read("HINT_MODELS")?,
            suspect: read("SUSPECT_MODELS")?,
            review: reviewers(&variable("REVIEW_MODELS")?)?,
            decide: read("DECIDE_MODELS")?,
        })
    }

    /// If this model is in the list of this kind.
    pub fn can(&self, kind: Kind, model: &str) -> bool {
        let list = match kind {
            Kind::Hint => &self.hint,
            Kind::Suspect => &self.suspect,
            Kind::Review => &self.review,
            Kind::Decide => &self.decide,
        };
        list.iter().any(|one| one == model)
    }

    /// Each kind that this model can do.
    pub fn all(&self, model: &str) -> Vec<Kind> {
        KINDS.into_iter().filter(|kind| self.can(*kind, model)).collect()
    }

    /// The kinds of task that `take` gives to this model when it asks for `asked`, or why it gives none. With no kind, these are the
    /// steps that the model can do. Nobody needs the end of the hints, so a model that can do a step gets one only when it asks.
    pub fn kinds(&self, asked: Option<Kind>, model: &str) -> Result<Vec<Kind>, String> {
        let can = self.all(model);
        if can.is_empty() {
            // It names no registered model: an AI would take one of them.
            return Err(format!(
                "REFUSED: the model {model} is not registered on this server. You did no task, and this does not say that the queue \
                 is empty. Do no task, tell the person, and do not try another name. Your last message is this text."
            ));
        }
        match asked {
            None if can == [Kind::Hint] => Ok(can),
            None => Ok(can.into_iter().filter(|kind| *kind != Kind::Hint).collect()),
            Some(asked) if can.contains(&asked) => Ok(vec![asked]),
            Some(asked) => {
                let can = can.into_iter().map(Kind::name).collect::<Vec<_>>().join(", ");
                let asked = asked.name();
                Err(format!(
                    "REFUSED: the model {model} cannot do {asked} tasks on this server, and can do only these kinds: {can}. You did \
                     no task, and this does not say that the queue is empty. Your last message is this text."
                ))
            }
        }
    }
}

/// The list for `review`. The two reviews of a report are of two different models, so with one model no review ends.
pub fn reviewers(text: &str) -> Result<Vec<String>, Failure> {
    let models = list("REVIEW_MODELS", text)?;
    if models.iter().all(|model| *model == models[0]) {
        return Err("REVIEW_MODELS has only one model: write two or more, because two different models review each report".into());
    }
    Ok(models)
}

/// Reads a list of models with commas between them. A mistake stops the start, because a wrong name permits nobody.
pub fn list(variable: &str, text: &str) -> Result<Vec<String>, Failure> {
    let read = |name: &str| {
        let name = name.trim();
        if name.is_empty() {
            return Err(format!(
                "{variable} has an empty name: write the models with one comma between them"
            ));
        }
        let right = model_name(name);
        if right != name {
            return Err(format!(
                "{variable} has the model `{name}`: write it as `{right}`, in lower case and with no provider and no suffix"
            ));
        }
        Ok(right)
    };
    Ok(text.split(',').map(read).collect::<Result<_, _>>()?)
}

/// One form for the name of a model. The same model at two providers, or with another price, is one model: so the part before the
/// last `/` and the part after `:` go away.
pub fn model_name(written: &str) -> String {
    let name = written.rsplit('/').next().unwrap_or_default();
    name.split(':').next().unwrap_or_default().trim().to_lowercase()
}
