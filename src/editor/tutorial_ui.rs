// Interactive tutorial: steps tick off by themselves, "Do this step for me" builds them
use super::EditorApp;
use crate::projects::tutorial as t;
use crate::story::*;
use eframe::egui::{self, Color32, RichText};

struct StepDef { title: &'static str, how: &'static str }

const STEPS: [StepDef; 9] = [
    StepDef { title: "Build a room", how: "Hierarchy tab: press + Box, then rename it 'Wall 1' in the Inspector.\nPress R and drag the boxes to make it long and thin (about 8 x 3 x 0.2).\nPress W and drag the arrows to place it. Cmd+D duplicates it for the next wall.\nLeave a gap in one wall for the door. Give every wall a name starting with 'Wall'." },
    StepDef { title: "Add the door", how: "Press + Box and name it exactly 'Door'.\nScale it to fill the gap in the wall (about 1.5 x 2.3 x 0.15).\nPick a brown colour in the Inspector." },
    StepDef { title: "Add the lever", how: "Press + Box and name it 'Lever'.\nMake it small (0.22 x 0.1 x 0.1) and red.\nPut it against a wall at hand height (y about 1.4)." },
    StepDef { title: "Add the cake", how: "Press + Box and name it 'Cake'. Make it pink and put it behind the door.\nA box named 'Table' under it looks nice." },
    StepDef { title: "Make the door move", how: "Story tab > Cutscenes > + Cutscene, name it 'Door opens'.\n+ Step at 0 s: Move object > Door, by y -2.35, over 1.6 s.\n+ Step at 1.8 s: Message 'The door is open!'" },
    StepDef { title: "Make the lever work", how: "Story > Triggers > + Trigger.\nWhen: Player presses E on > Lever.\nThen do: Set flag 'door_open' (true), then Play cutscene > Door opens." },
    StepDef { title: "Write the cake dialogue", how: "Story > Dialogues > + Dialogue, name it 'Cake'.\nClick node #0: speaker 'Cake', text 'Eat me?'.\n+ Choice 'Eat it!', then + Node, and drag the choice's dot onto the new node.\nClick the new node: + Action > Hide object > Cake." },
    StepDef { title: "Talk to the cake", how: "+ Trigger: When Player presses E on > Cake.\nThen do: Start dialogue > Cake." },
    StepDef { title: "Bonus: a quest", how: "Story > Quests > + Quest 'Cake time' with three objectives.\nAdd a trigger 'Game starts' > Start quest > Cake time.\nAdd Complete objective actions to the lever trigger and the cake node." },
];

fn is_move_door(a: &Action) -> bool {
    matches!(a, Action::MoveBy { object, .. } if object == "Door")
}

fn hides_cake(a: &Action) -> bool {
    matches!(a, Action::Hide { object } if object == "Cake")
}

fn on(tr: &Trigger, name: &str) -> bool {
    matches!(&tr.when, When::Interact { object } if object == name)
}

impl EditorApp {
    fn tut_has(&self, name: &str) -> bool {
        self.scene.objects.iter().any(|o| o.name == name)
    }

    fn tut_done(&self, i: usize) -> bool {
        let s = &self.story;
        match i {
            0 => self.scene.objects.iter().filter(|o| o.name.starts_with("Wall")).count() >= 3,
            1 => self.tut_has("Door"),
            2 => self.tut_has("Lever"),
            3 => self.tut_has("Cake"),
            4 => s.cutscenes.iter().any(|c| c.steps.iter().any(|st| is_move_door(&st.action)))
                || s.triggers.iter().any(|tr| tr.actions.iter().any(is_move_door)),
            5 => s.triggers.iter().any(|tr| on(tr, "Lever")
                && tr.actions.iter().any(|a| matches!(a, Action::PlayCutscene { .. }) || is_move_door(a))),
            6 => s.dialogues.iter().any(|d| d.nodes.iter().any(|n| {
                n.actions.iter().any(hides_cake) || n.choices.iter().any(|c| c.actions.iter().any(hides_cake))
            })),
            7 => s.triggers.iter().any(|tr| on(tr, "Cake")
                && tr.actions.iter().any(|a| matches!(a, Action::StartDialogue { .. }))),
            _ => s.quests.iter().any(|q| q.objectives.len() >= 3),
        }
    }

    fn tut_add_objects(&mut self, objs: Vec<crate::scene::Object>) {
        for o in objs {
            if !self.scene.objects.iter().any(|x| x.name == o.name) { self.scene.objects.push(o); }
        }
    }

    fn tut_do(&mut self, i: usize) {
        match i {
            0 => {
                self.tut_add_objects(t::room());
                if self.scene.lights.len() < 2 { self.scene.lights.extend(t::lights()); }
            }
            1 => self.tut_add_objects(vec![t::door()]),
            2 => self.tut_add_objects(t::lever()),
            3 => self.tut_add_objects(t::cake()),
            4 => {
                if !self.story.cutscenes.iter().any(|c| c.name == "Door opens") { self.story.cutscenes.push(t::door_cutscene()); }
            }
            5 => {
                if !self.story.cutscenes.iter().any(|c| c.name == "Door opens") { self.story.cutscenes.push(t::door_cutscene()); }
                self.story.triggers.push(t::lever_trigger());
                self.story.triggers.push(t::locked_trigger());
            }
            6 => {
                if !self.story.dialogues.iter().any(|d| d.name == "Cake") { self.story.dialogues.push(t::cake_dialogue()); }
            }
            7 => self.story.triggers.push(t::cake_trigger()),
            _ => {
                if !self.story.quests.iter().any(|q| q.name == t::QUEST) { self.story.quests.push(t::quest()); }
                self.story.triggers.push(t::start_trigger());
            }
        }
        self.status = format!("Tutorial step {} done for you (Cmd+Z to undo)", i + 1);
    }

    pub(super) fn tutorial_window(&mut self, ctx: &egui::Context) {
        if !self.tutorial_open { return; }
        let done: Vec<bool> = (0..STEPS.len()).map(|i| self.tut_done(i)).collect();
        let count = done.iter().filter(|d| **d).count();
        let first_open = done.iter().position(|d| !*d);
        let mut do_step = None;
        let mut open = true;
        egui::Window::new("Tutorial: lever, door, cake")
            .open(&mut open)
            .default_width(430.0)
            .default_pos([90.0, 120.0])
            .show(ctx, |ui| {
                ui.label("Make a tiny game: pull a lever on the wall to open a door, then eat the cake.");
                ui.label(RichText::new("Each step ticks off by itself when the engine sees you did it.").small().weak());
                ui.add(egui::ProgressBar::new(count as f32 / STEPS.len() as f32)
                    .text(format!("{count} / {} steps", STEPS.len())));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(470.0).show(ui, |ui| {
                    for (i, s) in STEPS.iter().enumerate() {
                        let mark = if done[i] { "[x]" } else { "[ ]" };
                        let mut title = RichText::new(format!("{mark} {}. {}", i + 1, s.title)).strong();
                        if done[i] { title = title.color(Color32::from_rgb(110, 200, 120)); }
                        egui::CollapsingHeader::new(title)
                            .id_source(("tutorial_step", i))
                            .default_open(first_open == Some(i))
                            .show(ui, |ui| {
                                for line in s.how.lines() { ui.label(line); }
                                if !done[i] && ui.button("Do this step for me").clicked() { do_step = Some(i); }
                            });
                    }
                    ui.separator();
                    ui.label(RichText::new("Play it").strong());
                    ui.label("Press Cmd+P. Look at the lever and press E, walk through the door, look at the cake, press E and choose 'Eat it!'.");
                    if count == STEPS.len() {
                        ui.label(RichText::new("All done! You made a game without writing code.").color(Color32::from_rgb(110, 200, 120)));
                    }
                });
            });
        if let Some(i) = do_step { self.tut_do(i); }
        if !open { self.tutorial_open = false; }
    }
}
