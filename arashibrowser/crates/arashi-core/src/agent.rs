use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentExecutionMode {
    LocalOnly,
    BringYourOwnKeys,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelProvider {
    Ollama,
    LmStudio,
    OpenAiCompatible,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCapability {
    pub key: String,
    pub description: String,
    pub local_safe: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub name: String,
    pub execution_mode: AgentExecutionMode,
    pub providers: Vec<ModelProvider>,
    pub capabilities: Vec<AgentCapability>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskPlan {
    pub goal: String,
    pub required_capabilities: Vec<String>,
    pub execution_mode: AgentExecutionMode,
}

impl AgentProfile {
    pub fn local_first() -> Self {
        Self {
            name: "Arashi Agent".into(),
            execution_mode: AgentExecutionMode::LocalOnly,
            providers: vec![
                ModelProvider::Ollama,
                ModelProvider::LmStudio,
                ModelProvider::OpenAiCompatible,
                ModelProvider::Anthropic,
                ModelProvider::Gemini,
            ],
            capabilities: vec![
                AgentCapability {
                    key: "navigate".into(),
                    description: "Open a page or tab under policy control".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "click".into(),
                    description: "Trigger browser interactions".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "extract".into(),
                    description: "Read structured content from a page".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "summarize".into(),
                    description: "Summarize captured browsing context".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "memory".into(),
                    description: "Store persistent user-approved memory".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "schedule".into(),
                    description: "Run repeatable tasks on a schedule".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "cowork".into(),
                    description: "Combine browser tasks with local file actions".into(),
                    local_safe: true,
                },
                AgentCapability {
                    key: "mcp".into(),
                    description: "Expose the browser as a tool runtime for external agents".into(),
                    local_safe: false,
                },
            ],
        }
    }

    pub fn has_capability(&self, key: &str) -> bool {
        self.capabilities
            .iter()
            .any(|capability| capability.key == key)
    }

    pub fn plan_for_goal(&self, goal: &str) -> AgentTaskPlan {
        let normalized = goal.to_ascii_lowercase();
        let mut required_capabilities = vec!["navigate".to_string()];

        if normalized.contains("click")
            || normalized.contains("fill")
            || normalized.contains("submit")
        {
            required_capabilities.push("click".to_string());
        }
        if normalized.contains("extract")
            || normalized.contains("research")
            || normalized.contains("scrape")
        {
            required_capabilities.push("extract".to_string());
        }
        if normalized.contains("summary") || normalized.contains("summarize") {
            required_capabilities.push("summarize".to_string());
        }
        if normalized.contains("save") || normalized.contains("note") || normalized.contains("file")
        {
            required_capabilities.push("cowork".to_string());
        }
        if normalized.contains("daily")
            || normalized.contains("schedule")
            || normalized.contains("hourly")
        {
            required_capabilities.push("schedule".to_string());
        }

        required_capabilities.sort();
        required_capabilities.dedup();

        let execution_mode = if required_capabilities.iter().all(|capability| {
            self.capabilities
                .iter()
                .find(|candidate| candidate.key == *capability)
                .map(|capability| capability.local_safe)
                .unwrap_or(false)
        }) {
            AgentExecutionMode::LocalOnly
        } else {
            AgentExecutionMode::Hybrid
        };

        AgentTaskPlan {
            goal: goal.into(),
            required_capabilities,
            execution_mode,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentExecutionMode, AgentProfile};

    #[test]
    fn planner_prefers_local_execution_when_possible() {
        let profile = AgentProfile::local_first();
        let plan = profile.plan_for_goal("Research a page and save a note");
        assert_eq!(plan.execution_mode, AgentExecutionMode::LocalOnly);
        assert!(plan.required_capabilities.contains(&"navigate".to_string()));
        assert!(plan.required_capabilities.contains(&"extract".to_string()));
        assert!(plan.required_capabilities.contains(&"cowork".to_string()));
    }
}
