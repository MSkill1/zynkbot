//! Kits: the System Controls section, the buttons above the message box and the list window talk to these.
//! The mechanism itself is in `crate::kits`.

use serde::Serialize;

async fn pool() -> Result<sqlx::SqlitePool, String> {
    sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| format!("Database: {}", e))
}

#[derive(Serialize)]
pub struct KitView {
    #[serde(flatten)]
    pub kit: crate::kits::Kit,
    pub enabled: bool,
    pub answers: serde_json::Map<String, serde_json::Value>,
    /// False only for a paid kit whose free days are over and that has no accepted code.
    pub unlocked: bool,
    /// free, beta, owned, trial or ended (crate::kits::Access).
    pub access: crate::kits::Access,
    /// Free days left, while access is "trial".
    pub trial_days_left: i64,
}

#[derive(Serialize)]
pub struct KitsView {
    pub kits: Vec<KitView>,
    /// Name and icon only; nothing behind them.
    pub future: Vec<(String, String)>,
    /// False in a copy built for the Play Store: the pages then show no price and no place
    /// to buy (Matt, 2026-12-09: a Play copy shows no price and sells nothing). A code
    /// someone already has can still be typed in.
    pub pay_here: bool,
}

#[tauri::command]
pub async fn list_kits() -> Result<KitsView, String> {
    let pool = pool().await?;
    let mut kits = Vec::new();
    for k in crate::kits::all() {
        // A paid kit already on when the store opens starts its free days the first time it is listed.
        if crate::kits::switched_on(&pool, &k.id).await { let _ = crate::kits::start_trial_if_due(&pool, k).await; }
        let (access, trial_days_left) = crate::kits::access(&pool, k).await;
        kits.push(KitView {
            kit: k.clone(),
            enabled: crate::kits::is_enabled(&pool, &k.id).await,
            unlocked: access != crate::kits::Access::Ended,
            access, trial_days_left,
            answers: crate::kits::answers(&pool, &k.id).await,
        });
    }
    pool.close().await;
    Ok(KitsView { kits, future: crate::kits::FUTURE_KITS.iter().map(|(n, i)| (n.to_string(), i.to_string())).collect(), pay_here: crate::commands::zynk_backup::pay_here() })
}

/// Switch a kit on or off; the opening answers travel with "on" (and may be edited later).
#[tauri::command]
pub async fn set_kit_enabled(kit_id: String, enabled: bool, answers: Option<serde_json::Map<String, serde_json::Value>>) -> Result<(), String> {
    let kit = crate::kits::get(&kit_id).ok_or_else(|| "unknown kit".to_string())?;
    let pool = pool().await?;
    if enabled && !crate::kits::is_unlocked(&pool, kit).await { pool.close().await; return Err("The free days are over. Enter a purchase code to switch it on again.".into()); }
    crate::kits::set_enabled(&pool, &kit_id, enabled).await?;
    if enabled {
        crate::kits::start_trial_if_due(&pool, kit).await?;
        // Diet brings the Scanner kit with it (kits::bring_along).
        for id in crate::kits::bring_along(&pool, kit).await? { println!("[Kits] {} on, with {}", id, kit_id); }
    }
    if let Some(a) = answers { crate::kits::set_answers(&pool, &kit_id, &a).await?; }
    pool.close().await;
    println!("[Kits] {} {}", kit_id, if enabled { "on" } else { "off" });
    Ok(())
}

#[tauri::command]
pub async fn kit_items(kit_id: String, user_id: String) -> Result<Vec<crate::kits::KitItem>, String> {
    let pool = pool().await?;
    let items = crate::kits::list_items(&pool, &user_id, &kit_id).await;
    pool.close().await;
    Ok(items)
}

/// An item typed into the list window.
#[tauri::command]
pub async fn kit_add_item(kit_id: String, user_id: String, name: String, section: Option<String>, quantity: Option<String>, left: Option<bool>) -> Result<i32, String> {
    let kit = crate::kits::get(&kit_id).ok_or("unknown kit")?;
    let pool = pool().await?;
    // A task typed with a time ("walk at 1 pm") keeps the time apart from its words (todo.rs).
    let r = if kit.id == "todo" { crate::kits::add_task(&pool, &user_id, kit, &name, &[], None).await.map(|t| t.id) }
        // A grocery item typed here says nothing of what is left: one the kitchen holds is
        // running low, any other is out (kits::add_grocery, KI-165).
        // `left`: the Kitchen's "What is left?" list knows which it is (2026-12-19), and says so:
        // some left is running low, none left is out, whatever the shelves hold at that moment.
        else if kit.id == "grocery" {
            match crate::kits::add_grocery(&pool, &user_id, kit, &name, section.as_deref(), quantity.as_deref(), None, None, true).await {
                Ok(id) => match left { Some(some) => crate::kits::set_low(&pool, id, some).await.map(|_| id), None => Ok(id) },
                Err(e) => Err(e),
            }
        }
        else { crate::kits::add_item(&pool, &user_id, kit, &name, section.as_deref(), quantity.as_deref(), None).await };
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

/// What the To-do window says after a task was typed with a way of repeating the app does
/// not do ("do the books every three months on the 1st at 9"): the sentence the chat says. None
/// for every other task. Until 2026-12-09 the window added such a task with its words and
/// no reminder, and said nothing.
#[tauri::command]
pub async fn todo_not_repeated_note(name: String) -> Result<Option<String>, String> {
    Ok(not_repeated_note(&name, chrono::Local::now().naive_local()))
}

fn not_repeated_note(name: &str, now: chrono::NaiveDateTime) -> Option<String> {
    let read = crate::kits::read_task(name, &[], None, now);
    if read.not_repeated { crate::kits::no_repeat_note(&[read.name]) } else { None }
}

/// A reminder's ring was stopped by hand on this computer: the other devices stop theirs.
#[tauri::command]
pub async fn todo_ring_stopped(at: i64, name: String) -> Result<usize, String> {
    Ok(crate::todo::tell_peers_ring_stopped(at, &name).await)
}

/// The to-do tasks whose time is still ahead: the reminders this device should hold.
#[tauri::command]
pub async fn todo_due() -> Result<Vec<crate::todo::DueTask>, String> {
    let pool = pool().await?;
    let r = crate::todo::due_tasks(&pool).await;
    pool.close().await;
    Ok(r)
}

/// The reminder form of the To-do window: a new task, or a change to one (`memory_id`).
#[tauri::command]
pub async fn todo_save_reminder(user_id: String, memory_id: Option<i32>, form: crate::kits::ReminderForm) -> Result<i32, String> {
    let kit = crate::kits::get("todo").ok_or("unknown kit")?;
    let pool = pool().await?;
    let r = crate::kits::save_reminder(&pool, &user_id, kit, memory_id, &form, chrono::Utc::now().timestamp()).await;
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

/// Take a task's time away, and its repeat when it has one; the task stays.
#[tauri::command]
pub async fn todo_clear_time(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kits::set_due(&pool, memory_id, None, false).await;
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

/// How many of an item to get: the plus and minus in the list window. None clears it.
#[tauri::command]
pub async fn kit_set_quantity(memory_id: i32, quantity: Option<String>) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kits::set_quantity(&pool, memory_id, quantity.as_deref()).await;
    pool.close().await;
    r
}

/// Tick (bought) or untick (needed).
#[tauri::command]
pub async fn kit_set_item_state(memory_id: i32, state: String) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kits::set_state(&pool, memory_id, &state).await;
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn kit_remove_item(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kits::remove_item(&pool, memory_id).await;
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

/// "Done shopping" on the Grocery list: returns how many items left the cart as bought.
#[tauri::command]
pub async fn kit_finish_shopping(kit_id: String, user_id: String) -> Result<usize, String> {
    let pool = pool().await?;
    let r = crate::kits::finish_shopping(&pool, &user_id, &kit_id).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn kit_forget_item(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kits::forget_item(&pool, memory_id).await;
    crate::todo::push_reminders(&pool).await;
    pool.close().await;
    r
}

/// The Kitchen window's dishes, newest first (meals.rs).
#[tauri::command]
pub async fn kitchen_meals(user_id: String) -> Result<Vec<crate::meals::Meal>, String> {
    let pool = pool().await?;
    let r = crate::meals::list(&pool, &user_id).await;
    pool.close().await;
    Ok(r)
}

/// "What did you make?": a new dish, or one made before made again today.
#[tauri::command]
pub async fn kitchen_meal_add(user_id: String, name: String) -> Result<crate::meals::Meal, String> {
    let pool = pool().await?;
    let r = crate::meals::add(&pool, &user_id, &name).await;
    pool.close().await;
    r
}

/// A dish's answer to "Save this to your recipes?" ("kept", "no", or "" to take it back),
/// and its old note cleared once that has moved into the recipe. A value left out stays as it is.
#[tauri::command]
pub async fn kitchen_meal_set(memory_id: i32, verdict: Option<String>, note: Option<String>) -> Result<crate::meals::Meal, String> {
    let pool = pool().await?;
    let r = crate::meals::set(&pool, memory_id, verdict.as_deref(), note.as_deref()).await;
    pool.close().await;
    r
}

/// The week's dinners, today onward (meals.rs, 2026-12-07).
#[tauri::command]
pub async fn kitchen_week(user_id: String) -> Result<Vec<crate::meals::PlanDay>, String> {
    let pool = pool().await?;
    let r = crate::meals::week(&pool, &user_id).await;
    pool.close().await;
    Ok(r)
}

/// A dish typed on a day in the Kitchen window; `day` is YYYY-MM-DD.
#[tauri::command]
pub async fn kitchen_plan_set(user_id: String, day: String, dish: String) -> Result<crate::meals::PlanDay, String> {
    let pool = pool().await?;
    let d = chrono::NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").map_err(|_| format!("'{}' is not a day", day))?;
    let r = crate::meals::plan_set(&pool, &user_id, d, &dish).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn kitchen_plan_clear(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::meals::plan_clear(&pool, memory_id).await;
    pool.close().await;
    r
}

/// "Keep" on a dinner Zynkbot suggested: it becomes the plan for its day.
#[tauri::command]
pub async fn kitchen_plan_keep(memory_id: i32) -> Result<crate::meals::PlanDay, String> {
    let pool = pool().await?;
    let r = crate::meals::plan_keep(&pool, memory_id).await;
    pool.close().await;
    r
}

/// "Clear the rest": the suggestions not kept are dropped. Returns how many.
#[tauri::command]
pub async fn kitchen_plan_drop_suggested(user_id: String) -> Result<usize, String> {
    let pool = pool().await?;
    let r = crate::meals::plan_drop_suggested(&pool, &user_id).await;
    pool.close().await;
    r
}

/// "Made it": the planned dish goes into Meals you made and the day is cleared.
#[tauri::command]
pub async fn kitchen_plan_made(user_id: String, memory_id: i32) -> Result<crate::meals::Meal, String> {
    let pool = pool().await?;
    let r = crate::meals::plan_made(&pool, &user_id, memory_id).await;
    pool.close().await;
    r
}

/// Leftovers of a dish (meals.rs, 2026-12-07): `until` is "finished", "keep", or a number of days.
#[tauri::command]
pub async fn kitchen_meal_keep(memory_id: i32, until: Option<String>) -> Result<crate::meals::Meal, String> {
    let pool = pool().await?;
    let r = crate::meals::set_until(&pool, memory_id, until.as_deref()).await;
    pool.close().await;
    r
}

/// "Froze it" on a dish's leftovers (freezer.rs, 2026-12-08): `count` portions go into the
/// freezer and the leftovers in the fridge are finished.
#[tauri::command]
pub async fn kitchen_freeze(memory_id: i32, count: u32) -> Result<crate::meals::Meal, String> {
    let pool = pool().await?;
    let r = async {
        let m = crate::meals::set_until(&pool, memory_id, None).await?;
        crate::freezer::add(&pool, &[(m.name.clone(), count.max(1))]).await?;
        // The freezer's entry of this name is the dish itself from here on (KI-216).
        crate::meals::mark_frozen(&pool, memory_id).await
    }.await;
    pool.close().await;
    r
}

/// Dishes picked for a large batch and not yet answered for (prep.rs, 2026-12-18).
#[tauri::command]
pub async fn kitchen_prep(user_id: String) -> Result<Vec<crate::prep::Picked>, String> {
    let pool = pool().await?;
    let r = crate::prep::pending(&pool, &user_id).await;
    pool.close().await;
    Ok(r)
}

/// "How many portions went in the freezer?", answered with a number: `count` portions of
/// the dish go into the freezer and the batch is answered for. Returns the freezer's entry
/// now. "None" is `count` 0: nothing goes in, and the batch is answered for.
#[tauri::command]
pub async fn kitchen_prep_frozen(user_id: String, prep_id: i32, memory_id: i32, count: u32) -> Result<String, String> {
    let pool = pool().await?;
    let r = crate::prep::frozen(&pool, &user_id, prep_id, memory_id, count).await;
    pool.close().await;
    r
}

/// What the Kitchen window shows of the days its fridge and freezer things came in
/// (kitchen_since.rs): whether the asking is on, and the things to ask "Still there?" about.
#[derive(serde::Serialize)]
pub struct SinceView {
    pub on: bool,
    pub old: Vec<crate::kitchen_since::Old>,
}

/// Read when the Kitchen window opens and after each change in it. The days are first brought
/// in step with the lists, so a thing a paired device put on a list has a day from here on.
#[tauri::command]
pub async fn kitchen_since(user_id: String) -> Result<SinceView, String> {
    let pool = pool().await?;
    let since = crate::kitchen_since::stamp(&pool).await;
    let answers = crate::kits::answers(&pool, "kitchen").await;
    let grocery = crate::kits::list_items(&pool, &user_id, "grocery").await;
    let old = crate::kitchen_since::old(&since, &answers, &grocery, crate::kitchen_since::today());
    pool.close().await;
    Ok(SinceView { on: !since.off, old })
}

/// "Yes" to "Still there?": `things` are (list, name) as kitchen_since gave them.
#[tauri::command]
pub async fn kitchen_still_there(things: Vec<(String, String)>) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kitchen_since::keep(&pool, &things).await;
    pool.close().await;
    r
}

/// The switch under the Kitchen window's lists: whether old things are asked about.
#[tauri::command]
pub async fn kitchen_since_switch(on: bool) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::kitchen_since::set_off(&pool, !on).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn kitchen_meal_forget(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::meals::forget(&pool, memory_id).await;
    pool.close().await;
    r
}

/// The Kitchen window's recipes, by name (recipes.rs, 2026-12-09).
#[tauri::command]
pub async fn kitchen_recipes(user_id: String) -> Result<Vec<crate::recipes::Recipe>, String> {
    let pool = pool().await?;
    // The recipe the kit comes with, the first time its recipes are listed.
    if crate::kits::example_recipe_once(&pool, &user_id).await { println!("[Kits] kitchen: the example recipe was added"); }
    let r = crate::recipes::list(&pool, &user_id).await;
    pool.close().await;
    Ok(r)
}

/// What "Add a recipe" kept, and a sentence for the window when it was not simply added:
/// the same text was there already, or the name was taken and this one got a number.
#[derive(Debug, Serialize)]
pub struct RecipeAdded {
    pub recipe: crate::recipes::Recipe,
    pub note: Option<String>,
}

/// A recipe pasted or typed in the Kitchen window.
#[tauri::command]
pub async fn kitchen_recipe_add(user_id: String, name: String, text: String) -> Result<RecipeAdded, String> {
    let pool = pool().await?;
    let r = crate::recipes::add(&pool, &user_id, &name, &text).await;
    pool.close().await;
    r.map(|(recipe, how)| {
        let note = match how {
            crate::recipes::How::New => None,
            crate::recipes::How::Already => Some(format!("That recipe is already saved, as {}.", recipe.name)),
            crate::recipes::How::NameTaken(wanted) => Some(format!("You already had a recipe called {}, so this one is {}.", wanted, recipe.name)),
        };
        RecipeAdded { recipe, note }
    })
}

/// A recipe's name and text as changed in the window. A value left out stays as it is.
/// Does this reply read like a recipe? For the two buttons under it. Nothing is read from
/// the database: the page asks this of every long reply while the Kitchen kit is on.
#[tauri::command]
pub fn kitchen_reply_recipe(text: String, asked: Option<String>) -> Option<crate::recipes::ReplyRecipe> {
    crate::recipes::reply_recipe(&text, asked.as_deref())
}

/// The Save recipe button under a reply. Returns the sentence to show.
#[tauri::command]
pub async fn kitchen_reply_save(user_id: String, text: String, asked: Option<String>) -> Result<String, String> {
    let pool = pool().await?;
    let r = crate::recipes::save_reply(&pool, &user_id, &text, asked.as_deref()).await;
    pool.close().await;
    Ok(r)
}

#[tauri::command]
pub async fn kitchen_recipe_set(memory_id: i32, name: Option<String>, text: Option<String>) -> Result<crate::recipes::Recipe, String> {
    let pool = pool().await?;
    let r = crate::recipes::set(&pool, memory_id, name.as_deref(), text.as_deref()).await;
    pool.close().await;
    r
}

/// "Save with a note" at the top of the Kitchen window: the note becomes the recipe's last
/// line, "Note: less paprika." (recipes::with_note).
#[tauri::command]
pub async fn kitchen_recipe_note(memory_id: i32, note: String) -> Result<crate::recipes::Recipe, String> {
    let pool = pool().await?;
    let r = crate::recipes::add_note(&pool, memory_id, &note).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn kitchen_recipe_forget(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::recipes::forget(&pool, memory_id).await;
    pool.close().await;
    r
}

/// "Forget everything from this kit": returns how many memories went.
#[tauri::command]
pub async fn forget_kit(kit_id: String, user_id: String) -> Result<usize, String> {
    let pool = pool().await?;
    let r = crate::kits::forget(&pool, &user_id, &kit_id).await;
    pool.close().await;
    r
}

/// A purchase code from containai.ai for a paid kit: checked with the store once, then
/// the kit is unlocked on every one of the user's devices (2026-12-03).
#[tauri::command]
pub async fn redeem_kit_code(kit_id: String, code: String) -> Result<(), String> {
    let kit = crate::kits::get(&kit_id).ok_or_else(|| "unknown kit".to_string())?;
    if !kit.paid { return Ok(()); }
    let pool = pool().await?;
    let r = crate::kits::redeem_code(&pool, kit, &code).await;
    pool.close().await;
    if r.is_ok() { println!("[Kits] {} unlocked with a purchase code", kit_id); }
    r
}

// ── the Diet snap-in's food log (crate::diet) ────────────────────────────────

#[derive(Serialize)]
pub struct DietDay { pub day: String, pub total: crate::diet::Numbers, pub entries: Vec<crate::diet::Entry> }

#[derive(Serialize)]
pub struct DietView {
    pub goals: crate::diet::Goals,
    /// The day asked for.
    pub day: DietDay,
    /// The seven days ending on it, oldest first, totals only.
    pub week: Vec<(String, crate::diet::Numbers)>,
}

/// The food log for a day (YYYY-MM-DD; empty is today) with the seven days that end on
/// `week_end` (the day itself when not given).
#[tauri::command]
pub async fn diet_view(user_id: String, day: Option<String>, week_end: Option<String>) -> Result<DietView, String> {
    let pool = pool().await?;
    let d = crate::diet::resolve_day(day.as_deref().unwrap_or(""), crate::diet::today());
    let end = week_end.as_deref().map(|w| crate::diet::resolve_day(w, d)).filter(|e| *e >= d).unwrap_or(d);
    let from = end - chrono::Duration::days(6);
    let fmt = |x: chrono::NaiveDate| x.format("%Y-%m-%d").to_string();
    let all = crate::diet::entries(&pool, &user_id, &fmt(from.min(d)), &fmt(end)).await;
    let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
    pool.close().await;
    let of = |day: &str| -> Vec<crate::diet::Entry> { all.iter().filter(|e| e.day == day).cloned().collect() };
    let week = (0..7).map(|i| { let day = fmt(from + chrono::Duration::days(i)); let t = crate::diet::total(&of(&day)); (day, t) }).collect();
    let entries = of(&fmt(d));
    Ok(DietView { goals, day: DietDay { day: fmt(d), total: crate::diet::total(&entries), entries }, week })
}

/// A line typed or dictated into the food log: "2 eggs", "6 oz ribeye", "protein bar 200 kcal
/// 20 g protein", or a sentence, "I had two eggs and toast for lunch".
#[tauri::command]
pub async fn diet_log(app: tauri::AppHandle, user_id: String, text: String, meal: Option<String>, day: Option<String>, backend: Option<String>) -> Result<Vec<crate::diet::Entry>, String> {
    use tauri::Emitter;
    let pool = pool().await?;
    let r = log_line(&pool, &user_id, &text, meal.as_deref(), day.as_deref(), backend.as_deref()).await;
    pool.close().await;
    if let Ok(es) = &r {
        let _ = app.emit("kit-items-changed", serde_json::json!({ "kits": ["diet"] }));
        for e in es.iter().filter(|e| e.source == "none") { let _ = app.emit("diet-estimate-wanted", serde_json::json!({ "id": e.id, "food": e.food, "amount": e.amount })); }
    }
    r
}

/// What `diet_log` does with the line: the entries it made, numbers and estimates included.
/// `backend`: the model the person has chosen, as the page names it.
pub(crate) async fn log_line(pool: &sqlx::SqlitePool, user_id: &str, text: &str, meal: Option<&str>, day: Option<&str>, backend: Option<&str>) -> Result<Vec<crate::diet::Entry>, String> {
    // The number under a barcode is not a food: the window looks it up before it comes here
    // (Matt typed one into the box, 2026-12-06, and got an entry named after the number).
    if crate::diet_online::barcode_in(text).is_some() { return Err("That is a barcode number. With \"Look up packaged foods online\" checked, the food log looks it up.".into()); }
    let chosen = backend.unwrap_or("local");
    let (meal, day) = (meal.unwrap_or(""), day.unwrap_or(""));
    let stated = crate::diet::stated_numbers(text);
    // Said as a sentence ("I had two eggs and toast for lunch"): the chosen model lists the
    // foods, the app checks the list against what was said, and each line is read as if it
    // had been typed (diet.rs, "a sentence said in the food log"). The meal the sentence
    // names goes before the one picked in the window. With nobody to ask, or a list that
    // does not hold, the line is read as it stands, as before.
    if stated.is_none() && crate::diet::said_as_sentence(text) {
        match foods_of_a_sentence(text, chosen).await {
            Some(crate::diet::Listed::Foods(foods)) => {
                let meal = crate::diet::meal_said(text).unwrap_or(meal);
                let mut out = Vec::new();
                for line in &foods {
                    let (amount, food) = crate::diet::split_amount(line);
                    out.extend(crate::diet::log(pool, user_id, &food, &amount, meal, day, None).await?);
                }
                estimate_unsure(pool, chosen, &mut out).await;
                return Ok(out);
            }
            // No food in it, by the model and by the table: nothing is logged, and the page says so.
            Some(crate::diet::Listed::Nothing) => return Err(NO_FOOD_SAID.into()),
            Some(crate::diet::Listed::Untrusted) | None => {}
        }
    }
    // With stated numbers the food is what comes before the first of them.
    let food_part = if stated.is_some() { crate::diet::before_numbers(text) } else { text.to_string() };
    // Several foods in one line are split first, so each keeps its own amount ("2 eggs and 3 slices of bacon").
    let parts = if stated.is_some() { vec![food_part.clone()] } else { crate::diet::split_foods(&food_part) };
    if parts.len() > 1 {
        let mut out = Vec::new();
        for part in &parts {
            let (amount, food) = crate::diet::split_amount(part);
            out.extend(crate::diet::log(pool, user_id, &food, &amount, meal, day, None).await?);
        }
        estimate_unsure(pool, chosen, &mut out).await;
        return Ok(out);
    }
    let (amount, food) = crate::diet::split_amount(&food_part);
    let mut es = crate::diet::log(pool, user_id, &food, &amount, meal, day, stated).await?;
    estimate_unsure(pool, chosen, &mut es).await;
    Ok(es)
}

/// Who lists the foods of a sentence said in the food log: the model the person has chosen,
/// when it is one of the four cloud providers with a key or their own server. The sentence
/// would go to that model in the conversation too. A model on the device is not asked
/// (SENTENCE_BY_DEVICE_MODEL, with what was tried).
fn sentence_backend(chosen: &str) -> Option<&str> {
    if crate::commands::chat::is_local_backend(chosen) { return SENTENCE_BY_DEVICE_MODEL.then_some(chosen); }
    if chosen == "custom" { return Some(chosen); }
    estimate_backend(chosen, false).filter(|(b, _)| chosen.to_lowercase().contains(b)).map(|(b, _)| b)
}

/// Is a model on the device asked to list the foods of a sentence?
const SENTENCE_BY_DEVICE_MODEL: bool = false;

/// What the food log says when a sentence said to it names no food or drink.
pub const NO_FOOD_SAID: &str = "No food or drink was found in that.";

/// What a sentence said in the food log comes to, as the chosen model lists its foods and
/// the app judges the list (diet::listed_foods). None when there is nobody to ask or no
/// answer came in time. The log gets counts, never the words.
async fn foods_of_a_sentence(said: &str, chosen: &str) -> Option<crate::diet::Listed> {
    let backend = sentence_backend(chosen)?;
    let prompt = crate::diet::sentence_prompt(said);
    let reply = match tokio::time::timeout(std::time::Duration::from_secs(20), crate::call_backend_with_prompt(&prompt, backend)).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(_)) => { println!("[Diet] a sentence in the food log: the model gave no list; read as it stands"); return None; }
        Err(_) => { println!("[Diet] a sentence in the food log: no list within 20 seconds; read as it stands"); return None; }
    };
    let listed = crate::diet::listed_foods(&reply, said);
    match &listed {
        crate::diet::Listed::Foods(foods) => println!("[Diet] a sentence in the food log: {} food(s) listed by the chosen model", foods.len()),
        crate::diet::Listed::Nothing => println!("[Diet] a sentence in the food log: no food or drink in it; nothing logged"),
        crate::diet::Listed::Untrusted => println!("[Diet] a sentence in the food log: the model's list held something that was not said, or left a food out; read as it stands"),
    }
    Some(listed)
}

/// The cloud model to ask for an estimate, as (backend, name to show). The chosen backend
/// when it is a cloud one: the dish was said to that model anyway. With a local model
/// chosen nothing is asked unless `any` (the person tapped the button in the food log):
/// then the first provider that has a key. The local test comes first, since a local
/// model's string is its file path and a path can hold a provider's name (2026-11-10).
fn estimate_backend(chosen: &str, any: bool) -> Option<(&'static str, &'static str)> {
    estimate_backend_with(chosen, any, |key| std::env::var(key).map(|v| !v.trim().is_empty()).unwrap_or(false))
}

/// `estimate_backend` with the question "is there a key of this name?" handed in.
fn estimate_backend_with(chosen: &str, any: bool, has: impl Fn(&str) -> bool) -> Option<(&'static str, &'static str)> {
    const CLOUD: [(&str, &str, &str); 4] = [("anthropic", "Claude", "ANTHROPIC_API_KEY"), ("openai", "GPT", "OPENAI_API_KEY"),
        ("xai", "Grok", "XAI_API_KEY"), ("mistral", "Mistral", "MISTRAL_API_KEY")];
    let local = crate::commands::chat::is_local_backend(chosen);
    if local && !any { return None; }
    if !local {
        let c = chosen.to_lowercase();
        if let Some((b, name, key)) = CLOUD.iter().find(|(b, _, _)| c.contains(b)) {
            return if has(key) { Some((*b, *name)) } else { None };
        }
    }
    CLOUD.iter().find(|(_, _, key)| has(key)).map(|(b, name, _)| (*b, *name))
}

/// What the food table is not sure of goes to the cloud model that is being talked to, and
/// its estimate is entered as one (KI-156, Matt, 2026-12-09, after an Applebee's fish and
/// chips was counted as an ounce of potato chips: "First the table and then a call for
/// anything that it doesn't immediately have information for"). Measured the same day on 55
/// restaurant menu items: the table within 20% of the published calories on 5 of 48, the
/// cloud models on 30 to 42 of 55. Only the chosen model is asked, and only when it is a
/// cloud one: the food was said to it anyway, and with a local model nothing leaves the
/// device, so there a guess that is only part of what was said is taken off and the entry
/// has no numbers. The person's own numbers are never asked about. A food with
/// products found online is asked about too, and the products stay to be picked (KI-162).
/// All are asked at once; one that fails or takes too long stays as the table left it.
/// Returns how many entries were given an estimate.
pub async fn estimate_unsure(pool: &sqlx::SqlitePool, chosen: &str, logged: &mut [crate::diet::Entry]) -> usize {
    let asked = if crate::commands::chat::is_local_backend(chosen) { None } else { estimate_backend(chosen, false).filter(|(b, _)| chosen.to_lowercase().contains(b)) };
    let Some((backend, name)) = asked else {
        // Nobody to ask (the phone's own model, or a cloud model that gives no estimates): a
        // row that answers for only part of what was said does not stand in for an estimate,
        // and the entry is logged with no numbers (diet::clear_guess, with what was measured).
        // A made dish the table has by its name keeps its typical numbers.
        for e in logged.iter_mut().filter(|e| e.source == "guess") {
            match crate::diet::clear_guess(pool, e.id).await {
                Ok(c) => {
                    if c.source == "none" { println!("[Diet] entry {}: nobody to ask for an estimate, and the table's row is only part of what was said: not kept (no numbers)", c.id); }
                    *e = c;
                }
                Err(err) => eprintln!("[Diet] could not take a guess off an entry ({})", err),
            }
        }
        return 0;
    };
    // Asked also when products online share the food's name (KI-162): until one is picked,
    // an estimate stands, not the table's guess (a salmon rice bowl had been counted as plain
    // salmon, 0 g of carbs). The products stay on offer and a label replaces the estimate.
    let wanted: Vec<usize> = logged.iter().enumerate().filter(|(_, e)| crate::diet::wants_estimate(e)).map(|(i, _)| i).collect();
    if wanted.is_empty() { return 0; }
    let asks = wanted.iter().map(|&i| {
        let prompt = crate::diet::estimate_prompt(&logged[i].food, &logged[i].amount);
        async move { (i, tokio::time::timeout(std::time::Duration::from_secs(20), crate::call_backend_with_prompt(&prompt, backend)).await) }
    }).collect::<Vec<_>>();
    let mut done = 0;
    for (i, reply) in futures::future::join_all(asks).await {
        let Some((numbers, basis)) = reply.ok().and_then(|r| r.ok()).and_then(|t| crate::diet::read_estimate(&t)) else { continue };
        match crate::diet::apply_estimate(pool, logged[i].id, &numbers, &basis, name).await {
            Ok(e) => { println!("[Diet] entry {} estimated by {}: {} kcal", e.id, name, e.numbers.kcal); logged[i] = e; done += 1; }
            Err(e) => eprintln!("[Diet] could not keep an estimate ({})", e),
        }
    }
    done
}

/// The cloud model the food log's "Ask a cloud model for an estimate" button would ask, by the
/// name the page shows, or nothing when there is none to ask. The page greys the button then
/// and says why (Matt, 2026-12-09: "would it be better just to have it grayed out and say
/// the phone's model is not advanced enough? You need an API call or enter manually"). The
/// model on the device is never asked for numbers.
#[tauri::command]
pub async fn diet_estimate_model(backend: Option<String>) -> Option<String> {
    estimate_backend(backend.as_deref().unwrap_or("local"), true).map(|(_, name)| name.to_string())
}

#[cfg(test)]
mod estimate_model_tests {
    use super::estimate_backend_with;
    #[test]
    fn with_no_key_there_is_nobody_to_ask_and_the_button_is_grey() {
        let none = |_: &str| false;
        assert_eq!(estimate_backend_with("local", true, none), None);
        assert_eq!(estimate_backend_with("/models/Sophro-4B-Q4_K_M.gguf", true, none), None);
        assert_eq!(estimate_backend_with("anthropic", true, none), None);
    }
    #[test]
    fn with_a_model_on_the_device_the_button_asks_the_first_provider_that_has_a_key() {
        let only_openai = |k: &str| k == "OPENAI_API_KEY";
        assert_eq!(estimate_backend_with("local", true, only_openai), Some(("openai", "GPT")));
        // Not by itself, though: a dish said to a model on the device stays on the device.
        assert_eq!(estimate_backend_with("local", false, only_openai), None);
        // A model file whose path holds a provider's name is still a model on the device.
        assert_eq!(estimate_backend_with("/home/x/anthropic-tests/model.gguf", false, |_| true), None);
    }
    #[test]
    fn a_chosen_cloud_model_is_the_one_asked() {
        let both = |k: &str| k == "OPENAI_API_KEY" || k == "MISTRAL_API_KEY";
        assert_eq!(estimate_backend_with("mistral", true, both), Some(("mistral", "Mistral")));
        assert_eq!(estimate_backend_with("openai", false, both), Some(("openai", "GPT")));
        // Chosen, and its key gone: nobody is asked in its place.
        assert_eq!(estimate_backend_with("anthropic", true, both), None);
    }
}

/// A cloud model's estimate for an entry that has no numbers (Matt, 2026-12-08). Nothing is
/// saved here: the page shows the numbers and the person takes them (diet_update) or not.
#[tauri::command]
pub async fn diet_estimate(memory_id: i32, backend: Option<String>, any: Option<bool>) -> Result<crate::diet::Estimate, String> {
    let Some((b, name)) = estimate_backend(backend.as_deref().unwrap_or("local"), any.unwrap_or(false)) else {
        return Err("No cloud model is set up to ask.".into());
    };
    let pool = pool().await?;
    let e = crate::diet::entry(&pool, memory_id).await;
    pool.close().await;
    let e = e?;
    let reply = tokio::time::timeout(std::time::Duration::from_secs(40), crate::call_backend_with_prompt(&crate::diet::estimate_prompt(&e.food, &e.amount), b)).await
        .map_err(|_| format!("{} took too long.", name))??;
    let (numbers, basis) = crate::diet::read_estimate(&reply).ok_or_else(|| format!("{} gave no estimate for {}.", name, e.food))?;
    println!("[Diet] estimate from {} for entry {}: {} kcal", name, e.id, numbers.kcal);
    let guess = e.source == "guess";
    Ok(crate::diet::Estimate { id: e.id, food: e.food, amount: e.amount, numbers, basis, model: name.to_string(),
        counted_as: if guess { e.matched } else { String::new() }, counted_kcal: if guess { e.numbers.kcal } else { 0.0 } })
}

/// A change to an entry: amount, meal, day, which food it is, or its numbers.
#[tauri::command]
pub async fn diet_update(memory_id: i32, change: crate::diet::Change) -> Result<crate::diet::Entry, String> {
    let pool = pool().await?;
    let r = crate::diet::update(&pool, memory_id, change).await;
    pool.close().await;
    r
}

/// Look a packaged food up by name, or by the digits under its barcode. Only with the tick box on.
#[tauri::command]
pub async fn diet_online_search(text: String) -> Result<Vec<crate::diet_online::Product>, String> {
    let pool = pool().await?;
    let allowed = crate::diet::online_allowed(&crate::kits::answers(&pool, "diet").await);
    pool.close().await;
    // The box is the permission: without it nothing leaves the device, whatever asked.
    if !allowed { return Err("Online lookup is off. Check \"Look up packaged foods online\" in the Food log first.".into()); }
    match crate::diet_online::barcode_in(&text) {
        Some(code) => Ok(crate::diet_online::by_barcode(&code).await?.into_iter().collect()),
        None => crate::diet_online::search(&text, 6).await,
    }
}

/// Log a product found by scanning its barcode, for the day and meal the window shows.
#[tauri::command]
pub async fn diet_log_product(app: tauri::AppHandle, user_id: String, product: crate::diet_online::Product, amount: Option<String>, meal: Option<String>, day: Option<String>) -> Result<crate::diet::Entry, String> {
    let pool = pool().await?;
    let r = crate::diet::log_product(&pool, &user_id, &product, amount.as_deref().unwrap_or(""), meal.as_deref().unwrap_or(""), day.as_deref().unwrap_or("")).await;
    pool.close().await;
    if r.is_ok() { let _ = tauri::Emitter::emit(&app, "kit-items-changed", ()); }
    r
}

/// Give an entry the numbers of the product the person picked from a lookup.
#[tauri::command]
pub async fn diet_online_apply(memory_id: i32, product: crate::diet_online::Product) -> Result<crate::diet::Entry, String> {
    let pool = pool().await?;
    let r = crate::diet::apply_product(&pool, memory_id, &product).await;
    pool.close().await;
    r
}

/// "Forget my numbers for this food": the food table decides again, the next time it is
/// logged and, when pressed on an entry (`memory_id`), for that entry at once.
#[tauri::command]
pub async fn diet_forget_own(app: tauri::AppHandle, user_id: String, food: String, memory_id: Option<i32>) -> Result<bool, String> {
    let pool = pool().await?;
    let r = match memory_id {
        Some(id) => crate::diet::forget_own_on_entry(&pool, &user_id, id).await.map(|_| true),
        None => crate::diet::forget_own(&pool, &user_id, &food).await,
    };
    pool.close().await;
    if r.is_ok() { let _ = tauri::Emitter::emit(&app, "kit-items-changed", ()); }
    r
}

/// "My foods": the foods whose numbers the person corrected or looked up, newest first.
#[tauri::command]
pub async fn diet_own_foods(user_id: String) -> Result<Vec<crate::diet::OwnFood>, String> {
    let pool = pool().await?;
    let mut all = crate::diet::own_foods(&pool, &user_id).await;
    pool.close().await;
    all.reverse();
    Ok(all)
}

#[derive(Serialize)]
pub struct DietProgress {
    pub goals: crate::diet::Goals,
    /// Each of the last `days` days, oldest first, with its totals and how many entries it has.
    pub days: Vec<(String, crate::diet::Numbers, usize)>,
    /// Every weight written down, oldest first. Empty for someone who does not track it.
    pub weights: Vec<crate::diet::Weight>,
}

/// The Progress page: the last days of the log against the goals, and the weights.
#[tauri::command]
pub async fn diet_progress(user_id: String, days: Option<i64>) -> Result<DietProgress, String> {
    let pool = pool().await?;
    let n = days.unwrap_or(30).clamp(7, 366);
    let end = crate::diet::today();
    let fmt = |x: chrono::NaiveDate| x.format("%Y-%m-%d").to_string();
    let all = crate::diet::entries(&pool, &user_id, &fmt(end - chrono::Duration::days(n - 1)), &fmt(end)).await;
    let goals = crate::diet::goals_from(&crate::kits::answers(&pool, "diet").await);
    let weights = crate::diet::weights(&pool, &user_id).await;
    pool.close().await;
    let days = (0..n).map(|i| {
        let day = fmt(end - chrono::Duration::days(n - 1 - i));
        let of: Vec<crate::diet::Entry> = all.iter().filter(|e| e.day == day).cloned().collect();
        (day, crate::diet::total(&of), of.len())
    }).collect();
    Ok(DietProgress { goals, days, weights })
}

#[tauri::command]
pub async fn diet_weight_set(app: tauri::AppHandle, user_id: String, day: Option<String>, value: f32, unit: Option<String>) -> Result<crate::diet::Weight, String> {
    let pool = pool().await?;
    let r = crate::diet::set_weight(&pool, &user_id, day.as_deref().unwrap_or(""), value, unit.as_deref().unwrap_or("lb")).await;
    pool.close().await;
    if r.is_ok() { let _ = tauri::Emitter::emit(&app, "kit-items-changed", ()); }
    r
}

#[tauri::command]
pub async fn diet_weight_delete(app: tauri::AppHandle, user_id: String, memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::diet::delete_weight(&pool, &user_id, memory_id).await;
    pool.close().await;
    if r.is_ok() { let _ = tauri::Emitter::emit(&app, "kit-items-changed", ()); }
    r
}

/// "Delete food log history" on the Progress page: every entry and every weight, after the
/// page's "Are you sure?". Returns how many of each went.
#[tauri::command]
pub async fn diet_delete_history(app: tauri::AppHandle, user_id: String) -> Result<(usize, usize), String> {
    let pool = pool().await?;
    let r = crate::diet::delete_history(&pool, &user_id).await;
    pool.close().await;
    if let Ok((food, weight)) = &r {
        println!("[Kits] diet: history deleted, {} entries and {} weights", food, weight);
        let _ = tauri::Emitter::emit(&app, "kit-items-changed", ());
    }
    r
}

/// Where the food log is saved as a file: the Zynkbot folder in the person's Documents on a
/// computer; on a phone the folder the Files app shows as "Zynkbot", which linked devices
/// can see (a sealed thread and a problem report are not put there: seal.rs, report.rs).
fn diet_export_dir() -> std::path::PathBuf { crate::documents::dir() }

/// The Save button under a reply: the reply's text as a Markdown file in the Zynkbot folder.
/// The file stays on this device; nothing is sent anywhere.
#[tauri::command]
pub async fn save_reply_document(text: String, title: Option<String>) -> Result<crate::documents::Saved, String> {
    crate::documents::save(title.as_deref().map(str::trim).filter(|t| !t.is_empty()), &text)
}

#[derive(Serialize)]
pub struct DietExport { pub name: String, pub path: String, pub entries: usize, pub on_phone: bool }

/// What the Scanner window shows for one barcode.
#[derive(serde::Serialize)]
pub struct ScanAnswer {
    pub code: String,
    /// "yours": a name the person typed for this barcode before (no request was made);
    /// "online": Open Food Facts has it; "none": nobody has it yet.
    pub from: &'static str,
    pub name: String,
    pub brand: String,
    /// The numbers, when it is a food the service has usable numbers for.
    pub product: Option<crate::diet_online::Product>,
}

/// One barcode for the Scanner kit, scanned or typed. The kit's switch is the permission:
/// with it off, or its free days over, nothing leaves the device. A name the person gave
/// this barcode is answered from the device and no request is made.
#[tauri::command]
pub async fn scan_lookup(user_id: String, code: String) -> Result<ScanAnswer, String> {
    let code = crate::diet_online::barcode_in(&code).ok_or("That is not a barcode number: it has 8 to 14 digits.")?;
    let pool = pool().await?;
    let on = crate::kits::is_enabled(&pool, "scanner").await;
    let mine = if on { crate::scanner::name_for(&pool, &user_id, &code).await } else { None };
    pool.close().await;
    if !on { return Err("The Scanner kit is off. Switch it on under Kits first.".into()); }
    if let Some(name) = mine { return Ok(ScanAnswer { code, from: "yours", name, brand: String::new(), product: None }); }
    Ok(match crate::diet_online::scan(&code).await? {
        Some(s) => ScanAnswer { code, from: "online", name: s.name, brand: s.brand, product: s.product },
        None => ScanAnswer { code, from: "none", name: String::new(), brand: String::new(), product: None },
    })
}

/// A scanned package the person already has goes in the kitchen, on the shelf where such a
/// thing is kept (Matt, 2026-12-12: "it might be something that you have and are not
/// buying"). Returns the sentence the Scanner page shows.
#[tauri::command]
pub async fn scan_to_kitchen(name: String) -> Result<String, String> {
    let name = crate::kits::kitchen_name(&name);
    if name.is_empty() { return Err("Type what it is called first.".into()); }
    let pool = pool().await?;
    if !crate::kits::is_enabled(&pool, "kitchen").await { pool.close().await; return Err("The Kitchen kit is off. Switch it on under Kits first.".into()); }
    let things = vec![name.clone()];
    let already = crate::kits::kitchen_already(&pool, crate::kits::KITCHEN, &things).await;
    let added = crate::kits::kitchen_add(&pool, crate::kits::KITCHEN, &things).await;
    pool.close().await;
    let added = added?;
    Ok(if let Some(a) = added.first() { format!("In your kitchen now: {}.", a) }
       else if let Some(a) = already.first() { format!("Already in your kitchen: {}.", a) }
       else { format!("{} is in your kitchen.", name) })
}

/// Keep the person's own name for a barcode, for the next scan of it.
#[tauri::command]
pub async fn scan_remember(user_id: String, code: String, name: String) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::scanner::remember(&pool, &user_id, &code, &name).await;
    pool.close().await;
    r
}

/// Save the food log as a spreadsheet file (CSV), every day of it or the last `days`. The
/// file stays on this device; nothing is sent anywhere.
#[tauri::command]
pub async fn diet_export(user_id: String, days: Option<i64>) -> Result<DietExport, String> {
    let pool = pool().await?;
    let end = crate::diet::today();
    let fmt = |x: chrono::NaiveDate| x.format("%Y-%m-%d").to_string();
    let from = days.map(|n| fmt(end - chrono::Duration::days(n.clamp(1, 3660) - 1))).unwrap_or_else(|| "0000-00-00".into());
    let entries = crate::diet::entries(&pool, &user_id, &from, &fmt(end)).await;
    let weights: Vec<crate::diet::Weight> = crate::diet::weights(&pool, &user_id).await.into_iter().filter(|w| w.day >= from).collect();
    pool.close().await;
    if entries.is_empty() && weights.is_empty() { return Err("There is nothing in the food log to save yet.".into()); }
    let first = entries.iter().map(|e| e.day.clone()).min().unwrap_or_else(|| fmt(end));
    let name = format!("food-log-{}-to-{}.csv", first, fmt(end));
    let dir = diet_export_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make the folder: {}", e))?;
    let path = dir.join(&name);
    std::fs::write(&path, crate::diet::csv(&entries, &weights)).map_err(|e| format!("Could not write the file: {}", e))?;
    println!("[Diet] food log saved as a file: {} entries", entries.len());
    Ok(DietExport { name, path: path.to_string_lossy().to_string(), entries: entries.len(), on_phone: cfg!(target_os = "android") })
}

#[tauri::command]
pub async fn diet_delete(memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::diet::delete(&pool, memory_id).await;
    pool.close().await;
    r
}

/// Favorites: foods kept to log again with one tap (crate::diet, "favorites").
#[tauri::command]
pub async fn diet_favorites(user_id: String) -> Result<Vec<crate::diet::Favorite>, String> {
    let pool = pool().await?;
    let all = crate::diet::favorites(&pool, &user_id).await;
    pool.close().await;
    Ok(all)
}

#[tauri::command]
pub async fn diet_favorite_keep(user_id: String, memory_id: i32) -> Result<crate::diet::Favorite, String> {
    let pool = pool().await?;
    let r = crate::diet::keep_favorite(&pool, &user_id, memory_id).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn diet_favorite_forget(user_id: String, memory_id: i32) -> Result<(), String> {
    let pool = pool().await?;
    let r = crate::diet::forget_favorite(&pool, &user_id, memory_id).await;
    pool.close().await;
    r
}

#[tauri::command]
pub async fn diet_favorite_log(app: tauri::AppHandle, user_id: String, memory_id: i32, meal: Option<String>, day: Option<String>) -> Result<crate::diet::Entry, String> {
    use tauri::Emitter;
    let pool = pool().await?;
    let r = crate::diet::log_favorite(&pool, &user_id, memory_id, meal.as_deref().unwrap_or(""), day.as_deref().unwrap_or("")).await;
    pool.close().await;
    if r.is_ok() { let _ = app.emit("kit-items-changed", serde_json::json!({ "kits": ["diet"] })); }
    r
}

/// Other foods in the table an entry could be: (id, USDA's name).
#[tauri::command]
pub fn diet_alternatives(food: String) -> Vec<(u32, String)> { crate::diet::alternatives(&food, 6) }

#[cfg(test)]
mod tests {
    use super::not_repeated_note;

    /// The To-do window's add box: a repeat the app does not do is said, and nothing else is.
    #[test]
    fn the_window_is_told_when_a_typed_repeat_is_not_done() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(9, 30, 0).unwrap();
        let note = not_repeated_note("do the books every three months on the 1st at 9", now).expect("a note");
        assert!(note.contains("on the list with no reminder"), "{note}");
        assert!(not_repeated_note("check the filters every month at 9", now).is_some());
        for plain in ["renew my passport", "walk at 1 pm", "write the blog post every Friday at nine", "call mom every Sunday", "pay the rent every month on the 1st at 9",
            "write the blog post every other Friday at nine", "file the taxes every year on April 1 at 10 am"] {
            assert_eq!(not_repeated_note(plain, now), None, "{plain}");
        }
    }
}
