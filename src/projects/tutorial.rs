// "Lever, Door, Cake": a tiny game made only with scene objects + story tools.
// The pieces are public so the editor tutorial can build them step by step.
use crate::math::Vec3;
use crate::scene::{Light, Object, Scene};
use crate::story::*;

pub const FOLDER: &str = "demo_tutorial_cake";
pub const QUEST: &str = "Cake time";

pub const INTRO: &str = "How Lever, Door, Cake is built

This game uses no code at all: only objects in the scene and the Story tab.
- Objects: walls, a Door, a Lever on the east wall, a Table with a Cake, Candle and Flame behind the door.
- Quest 'Cake time' with three objectives: find the lever, open the door, eat the cake.
- Trigger 'Intro' (game starts): starts the quest and shows a hint.
- Trigger 'Locked door' (E on Door while the flag door_open is false): says it won't budge.
- Trigger 'Pull lever' (E on Lever): sets door_open, completes objectives 0 and 1, plays the cutscene 'Door opens'.
- Cutscene 'Door opens': flicks the lever down, slides the door into the floor, then shows a message.
- Trigger 'Eat cake' (E on Cake): starts the dialogue 'Cake'.
- Dialogue 'Cake': 'Eat it!' leads to a node that hides the cake and completes the last objective.

Try it: press Play, look around with the mouse, and press E on things.
Then open Help > Tutorial: lever, door, cake to build it yourself in a new project.";

fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

pub fn room() -> Vec<Object> {
    let wall = v(0.86, 0.82, 0.74);
    vec![
        Object::plane("Floor", Vec3::default(), v(0.0, 1.0, 0.0)),
        Object::cuboid("Wall South", v(0.0, 1.5, 6.0), v(8.0, 3.0, 0.2), wall),
        Object::cuboid("Wall East", v(4.0, 1.5, -1.0), v(0.2, 3.0, 14.0), wall),
        Object::cuboid("Wall West", v(-4.0, 1.5, -1.0), v(0.2, 3.0, 14.0), wall),
        Object::cuboid("Wall North Left", v(-2.375, 1.5, -2.0), v(3.25, 3.0, 0.2), wall),
        Object::cuboid("Wall North Right", v(2.375, 1.5, -2.0), v(3.25, 3.0, 0.2), wall),
        Object::cuboid("Wall Above Door", v(0.0, 2.65, -2.0), v(1.5, 0.7, 0.2), wall),
        Object::cuboid("Wall Back", v(0.0, 1.5, -8.0), v(8.0, 3.0, 0.2), wall),
    ]
}

pub fn lights() -> Vec<Light> {
    vec![
        Light { position: v(0.0, 2.8, 2.0), intensity: 0.8 },
        Light { position: v(0.0, 2.8, -5.0), intensity: 0.7 },
    ]
}

pub fn door() -> Object {
    Object::cuboid("Door", v(0.0, 1.15, -2.0), v(1.5, 2.3, 0.15), v(0.45, 0.28, 0.14))
}

pub fn lever() -> Vec<Object> {
    vec![
        Object::cuboid("Lever Plate", v(3.88, 1.3, 1.0), v(0.04, 0.6, 0.4), v(0.4, 0.4, 0.45)),
        Object::cuboid("Lever", v(3.75, 1.45, 1.0), v(0.22, 0.1, 0.1), v(0.85, 0.15, 0.12)),
    ]
}

pub fn cake() -> Vec<Object> {
    let mut flame = Object::sphere("Flame", v(0.0, 1.44, -5.5), 0.04, v(1.0, 0.75, 0.3), 0.0);
    flame.material.emissive = 1.0;
    vec![
        Object::cuboid("Table", v(0.0, 0.45, -5.5), v(1.4, 0.9, 0.9), v(0.55, 0.36, 0.2)),
        Object::cuboid("Cake", v(0.0, 1.05, -5.5), v(0.5, 0.3, 0.5), v(0.95, 0.6, 0.7)),
        Object::cuboid("Candle", v(0.0, 1.3, -5.5), v(0.05, 0.2, 0.05), v(0.95, 0.95, 0.9)),
        flame,
    ]
}

pub fn scene() -> Scene {
    let mut s = Scene::demo();
    s.objects = room();
    s.objects.push(door());
    s.objects.extend(lever());
    s.objects.extend(cake());
    s.lights = lights();
    s.scripts.clear();
    s
}

pub fn quest() -> Quest {
    Quest {
        name: QUEST.into(),
        description: "Get to the cake and eat it.".into(),
        objectives: vec!["Find the lever".into(), "Open the door".into(), "Eat the cake".into()],
    }
}

pub fn start_trigger() -> Trigger {
    Trigger {
        name: "Intro".into(),
        when: When::Start,
        actions: vec![
            Action::StartQuest { quest: QUEST.into() },
            Action::Message { text: "Find a way to the cake! Look at things and press E.".into() },
        ],
        once: true,
        ..Default::default()
    }
}

pub fn door_cutscene() -> Cutscene {
    Cutscene {
        name: "Door opens".into(),
        steps: vec![
            Step { at: 0.0, action: Action::MoveBy { object: "Lever".into(), by: [0.0, -0.3, 0.0], secs: 0.25 } },
            Step { at: 0.4, action: Action::MoveBy { object: "Door".into(), by: [0.0, -2.35, 0.0], secs: 1.6 } },
            Step { at: 2.1, action: Action::Message { text: "The door is open!".into() } },
        ],
    }
}

pub fn lever_trigger() -> Trigger {
    Trigger {
        name: "Pull lever".into(),
        when: When::Interact { object: "Lever".into() },
        actions: vec![
            Action::SetFlag { flag: "door_open".into(), value: true },
            Action::CompleteObjective { quest: QUEST.into(), objective: 0 },
            Action::CompleteObjective { quest: QUEST.into(), objective: 1 },
            Action::PlayCutscene { name: "Door opens".into() },
        ],
        once: true,
        ..Default::default()
    }
}

pub fn locked_trigger() -> Trigger {
    Trigger {
        name: "Locked door".into(),
        when: When::Interact { object: "Door".into() },
        cond: Cond { flag: "door_open".into(), flag_is: false, item: String::new() },
        actions: vec![Action::Message { text: "It won't budge. Maybe there's a lever somewhere?".into() }],
        once: false,
    }
}

pub fn cake_dialogue() -> Dialogue {
    let mut d = Dialogue { name: "Cake".into(), ..Default::default() };
    let a = d.add_node("Cake", "A delicious chocolate cake. Eat it?", [40.0, 40.0]);
    let b = d.add_node("You", "Mmm! Best cake ever.", [340.0, 40.0]);
    d.start = a;
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == a) {
        n.choices = vec![
            Choice { text: "Eat it!".into(), next: Some(b), ..Default::default() },
            Choice { text: "Not yet".into(), next: None, ..Default::default() },
        ];
    }
    if let Some(n) = d.nodes.iter_mut().find(|n| n.id == b) {
        n.actions = vec![
            Action::Hide { object: "Cake".into() },
            Action::Hide { object: "Candle".into() },
            Action::Hide { object: "Flame".into() },
            Action::SetFlag { flag: "cake_eaten".into(), value: true },
            Action::CompleteObjective { quest: QUEST.into(), objective: 2 },
        ];
    }
    d
}

pub fn cake_trigger() -> Trigger {
    Trigger {
        name: "Eat cake".into(),
        when: When::Interact { object: "Cake".into() },
        cond: Cond { flag: "cake_eaten".into(), flag_is: false, item: String::new() },
        actions: vec![Action::StartDialogue { name: "Cake".into() }],
        once: false,
    }
}

pub fn story() -> Story {
    Story {
        dialogues: vec![cake_dialogue()],
        quests: vec![quest()],
        cutscenes: vec![door_cutscene()],
        triggers: vec![start_trigger(), locked_trigger(), lever_trigger(), cake_trigger()],
        ..Default::default()
    }
}
