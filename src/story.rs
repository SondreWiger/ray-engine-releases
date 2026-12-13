// Story data: dialogues, quests, items, cutscenes and triggers.
// Saved next to the scene as <scene>.story.json
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn yes() -> bool { true }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum Action {
    #[default]
    Nothing,
    Message { text: String },
    SetFlag { flag: String, value: bool },
    GiveItem { item: String },
    TakeItem { item: String },
    StartQuest { quest: String },
    CompleteObjective { quest: String, objective: usize },
    StartDialogue { name: String },
    PlayCutscene { name: String },
    Show { object: String },
    Hide { object: String },
    MoveBy { object: String, by: [f32; 3], secs: f32 },
    CameraTo { pos: [f32; 3], yaw: f32, pitch: f32, secs: f32 },
    Fade { to: f32, secs: f32 },
}

impl Action {
    pub const KINDS: [&'static str; 14] = [
        "Nothing", "Message", "Set flag", "Give item", "Take item", "Start quest",
        "Complete objective", "Start dialogue", "Play cutscene", "Show object",
        "Hide object", "Move object", "Camera to", "Fade",
    ];
    pub fn kind(&self) -> usize {
        match self {
            Action::Nothing => 0, Action::Message { .. } => 1, Action::SetFlag { .. } => 2,
            Action::GiveItem { .. } => 3, Action::TakeItem { .. } => 4, Action::StartQuest { .. } => 5,
            Action::CompleteObjective { .. } => 6, Action::StartDialogue { .. } => 7,
            Action::PlayCutscene { .. } => 8, Action::Show { .. } => 9, Action::Hide { .. } => 10,
            Action::MoveBy { .. } => 11, Action::CameraTo { .. } => 12, Action::Fade { .. } => 13,
        }
    }
    pub fn make(k: usize) -> Action {
        let s = String::new;
        match k {
            1 => Action::Message { text: "Hello!".into() },
            2 => Action::SetFlag { flag: s(), value: true },
            3 => Action::GiveItem { item: s() },
            4 => Action::TakeItem { item: s() },
            5 => Action::StartQuest { quest: s() },
            6 => Action::CompleteObjective { quest: s(), objective: 0 },
            7 => Action::StartDialogue { name: s() },
            8 => Action::PlayCutscene { name: s() },
            9 => Action::Show { object: s() },
            10 => Action::Hide { object: s() },
            11 => Action::MoveBy { object: s(), by: [0.0, 2.0, 0.0], secs: 1.0 },
            12 => Action::CameraTo { pos: [0.0, 2.0, 5.0], yaw: 0.0, pitch: 0.0, secs: 1.5 },
            13 => Action::Fade { to: 1.0, secs: 1.0 },
            _ => Action::Nothing,
        }
    }
}

/// Condition: empty fields mean "always true"
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cond {
    #[serde(default)] pub flag: String,
    #[serde(default = "yes")] pub flag_is: bool,
    #[serde(default)] pub item: String,
}

impl Default for Cond {
    fn default() -> Self { Self { flag: String::new(), flag_is: true, item: String::new() } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Choice {
    pub text: String,
    #[serde(default)] pub next: Option<usize>,
    #[serde(default)] pub cond: Cond,
    #[serde(default)] pub actions: Vec<Action>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct DNode {
    pub id: usize,
    pub speaker: String,
    pub text: String,
    #[serde(default)] pub choices: Vec<Choice>,
    #[serde(default)] pub actions: Vec<Action>,
    #[serde(default)] pub pos: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Dialogue {
    pub name: String,
    #[serde(default)] pub nodes: Vec<DNode>,
    #[serde(default)] pub start: usize,
    #[serde(default)] pub next_id: usize,
}

impl Dialogue {
    pub fn new(name: &str) -> Self {
        let mut d = Dialogue { name: name.into(), ..Default::default() };
        d.add_node("Someone", "Hello there!", [40.0, 40.0]);
        d
    }
    pub fn add_node(&mut self, speaker: &str, text: &str, pos: [f32; 2]) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(DNode { id, speaker: speaker.into(), text: text.into(), pos, ..Default::default() });
        id
    }
    pub fn node(&self, id: usize) -> Option<&DNode> { self.nodes.iter().find(|n| n.id == id) }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Quest {
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub objectives: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ItemDef {
    pub name: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub color: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Step {
    pub at: f32,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Cutscene {
    pub name: String,
    #[serde(default)] pub steps: Vec<Step>,
}

impl Cutscene {
    pub fn length(&self) -> f32 {
        self.steps.iter().map(|s| s.at + match &s.action {
            Action::MoveBy { secs, .. } | Action::CameraTo { secs, .. } | Action::Fade { secs, .. } => *secs,
            _ => 0.0,
        }).fold(0.0, f32::max)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum When {
    #[default]
    Start,
    Interact { object: String },
    Enter { object: String },
    FlagSet { flag: String },
}

impl When {
    pub const KINDS: [&'static str; 4] = ["Game starts", "Player presses E on", "Player walks into", "Flag becomes true"];
    pub fn kind(&self) -> usize {
        match self { When::Start => 0, When::Interact { .. } => 1, When::Enter { .. } => 2, When::FlagSet { .. } => 3 }
    }
    pub fn make(k: usize) -> When {
        match k {
            1 => When::Interact { object: String::new() },
            2 => When::Enter { object: String::new() },
            3 => When::FlagSet { flag: String::new() },
            _ => When::Start,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Trigger {
    pub name: String,
    #[serde(default)] pub when: When,
    #[serde(default)] pub cond: Cond,
    #[serde(default)] pub actions: Vec<Action>,
    #[serde(default = "yes")] pub once: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Story {
    #[serde(default)] pub dialogues: Vec<Dialogue>,
    #[serde(default)] pub quests: Vec<Quest>,
    #[serde(default)] pub items: Vec<ItemDef>,
    #[serde(default)] pub cutscenes: Vec<Cutscene>,
    #[serde(default)] pub triggers: Vec<Trigger>,
    #[serde(default)] pub start_items: Vec<String>,
}

impl Story {
    pub fn path_beside(scene: &Path) -> PathBuf { scene.with_extension("story.json") }

    pub fn load_beside(scene: &Path) -> Story {
        fs::read_to_string(Self::path_beside(scene)).ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_beside(&self, scene: &Path) {
        let p = Self::path_beside(scene);
        if *self == Story::default() && !p.exists() { return; }
        if let Ok(j) = serde_json::to_string_pretty(self) { let _ = fs::write(p, j); }
    }
}
