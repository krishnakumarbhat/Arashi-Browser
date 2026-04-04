use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::agent::AgentProfile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkflowAction {
    Navigate { url: String },
    ExtractText { selector: String },
    SaveNote { path: String },
    Summarize { instructions: String },
    Schedule { cron: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub id: String,
    pub label: String,
    pub capability: String,
    pub depends_on: Vec<String>,
    pub action: WorkflowAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
    pub name: String,
    pub steps: Vec<WorkflowStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowValidationError {
    DuplicateStepId(String),
    UnknownDependency {
        step_id: String,
        dependency_id: String,
    },
    UnknownCapability {
        step_id: String,
        capability: String,
    },
    CyclicDependency(String),
}

impl fmt::Display for WorkflowValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateStepId(step_id) => {
                write!(formatter, "duplicate workflow step id: {step_id}")
            }
            Self::UnknownDependency {
                step_id,
                dependency_id,
            } => write!(
                formatter,
                "workflow step {step_id} depends on missing step {dependency_id}"
            ),
            Self::UnknownCapability {
                step_id,
                capability,
            } => write!(
                formatter,
                "workflow step {step_id} references unknown capability {capability}"
            ),
            Self::CyclicDependency(step_id) => {
                write!(
                    formatter,
                    "workflow dependency cycle detected around step {step_id}"
                )
            }
        }
    }
}

impl std::error::Error for WorkflowValidationError {}

impl Workflow {
    pub fn validate(&self, profile: &AgentProfile) -> Result<(), WorkflowValidationError> {
        let mut steps_by_id = HashMap::new();
        for step in &self.steps {
            if steps_by_id.insert(step.id.as_str(), step).is_some() {
                return Err(WorkflowValidationError::DuplicateStepId(step.id.clone()));
            }
            if !profile.has_capability(&step.capability) {
                return Err(WorkflowValidationError::UnknownCapability {
                    step_id: step.id.clone(),
                    capability: step.capability.clone(),
                });
            }
        }

        for step in &self.steps {
            for dependency in &step.depends_on {
                if !steps_by_id.contains_key(dependency.as_str()) {
                    return Err(WorkflowValidationError::UnknownDependency {
                        step_id: step.id.clone(),
                        dependency_id: dependency.clone(),
                    });
                }
            }
        }

        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        for step in &self.steps {
            self.visit(step, &steps_by_id, &mut visiting, &mut visited)?;
        }

        Ok(())
    }

    fn visit<'a>(
        &'a self,
        step: &'a WorkflowStep,
        steps_by_id: &HashMap<&'a str, &'a WorkflowStep>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Result<(), WorkflowValidationError> {
        if visited.contains(step.id.as_str()) {
            return Ok(());
        }
        if !visiting.insert(step.id.as_str()) {
            return Err(WorkflowValidationError::CyclicDependency(step.id.clone()));
        }

        for dependency in &step.depends_on {
            let dependency_step = steps_by_id
                .get(dependency.as_str())
                .expect("dependencies are checked before cycle validation");
            self.visit(dependency_step, steps_by_id, visiting, visited)?;
        }

        visiting.remove(step.id.as_str());
        visited.insert(step.id.as_str());
        Ok(())
    }
}

pub fn example_research_workflow() -> Workflow {
    Workflow {
        name: "Research and Save Note".into(),
        steps: vec![
            WorkflowStep {
                id: "open".into(),
                label: "Open target page".into(),
                capability: "navigate".into(),
                depends_on: vec![],
                action: WorkflowAction::Navigate {
                    url: "https://example.com".into(),
                },
            },
            WorkflowStep {
                id: "extract".into(),
                label: "Extract main text".into(),
                capability: "extract".into(),
                depends_on: vec!["open".into()],
                action: WorkflowAction::ExtractText {
                    selector: "main".into(),
                },
            },
            WorkflowStep {
                id: "summarize".into(),
                label: "Summarize content".into(),
                capability: "summarize".into(),
                depends_on: vec!["extract".into()],
                action: WorkflowAction::Summarize {
                    instructions: "Create a concise research summary".into(),
                },
            },
            WorkflowStep {
                id: "save".into(),
                label: "Save local note".into(),
                capability: "cowork".into(),
                depends_on: vec!["summarize".into()],
                action: WorkflowAction::SaveNote {
                    path: "notes/arashi-summary.md".into(),
                },
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::{
        example_research_workflow, Workflow, WorkflowAction, WorkflowStep, WorkflowValidationError,
    };
    use crate::agent::AgentProfile;

    #[test]
    fn example_workflow_is_valid() {
        let workflow = example_research_workflow();
        let profile = AgentProfile::local_first();
        assert!(workflow.validate(&profile).is_ok());
    }

    #[test]
    fn workflow_rejects_unknown_dependency() {
        let workflow = Workflow {
            name: "Broken workflow".into(),
            steps: vec![WorkflowStep {
                id: "extract".into(),
                label: "Extract missing page".into(),
                capability: "extract".into(),
                depends_on: vec!["open".into()],
                action: WorkflowAction::ExtractText {
                    selector: "main".into(),
                },
            }],
        };

        let profile = AgentProfile::local_first();
        let error = workflow.validate(&profile).unwrap_err();
        assert_eq!(
            error,
            WorkflowValidationError::UnknownDependency {
                step_id: "extract".into(),
                dependency_id: "open".into(),
            }
        );
    }
}
