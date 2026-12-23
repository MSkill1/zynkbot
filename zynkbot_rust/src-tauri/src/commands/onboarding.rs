use crate::{insert_memory, extract_names_from_response, read_user_profile, write_user_profile, kb_rag};

/// Store an onboarding response as a memory
#[tauri::command]
pub async fn store_onboarding_response(
    user_id: String,
    question_id: String,
    question: String,
    answer: String,
    session_id: Option<String>,
) -> Result<i32, String> {
    println!("[Rust] store_onboarding_response called - question_id: {}", question_id);

    // The onboarding is also kept as a conversation named "Onboarding" (one per run,
    // the dialog picks the id), question then answer, so each onboarding memory has a
    // thread to open from the Memory Manager like any other (Matt, 2026-10-16).
    if let Some(sid) = session_id.as_deref().filter(|s| !s.is_empty()) {
        let pool = sqlx::SqlitePool::connect(&crate::db::get_db_url()).await.map_err(|e| e.to_string())?;
        crate::conversation_history::open_session(&pool, sid, &user_id, "Onboarding", "none", "sovereign")
            .await.map_err(|e| e.to_string())?;
        for (role, text, mode) in [("assistant", question.as_str(), "system"), ("user", answer.as_str(), "typed")] {
            sqlx::query(
                "INSERT OR IGNORE INTO conversation_messages
                     (session_id, user_id, role, content, model_backend, containment_mode, created_at, input_mode)
                 VALUES (?, ?, ?, ?, 'none', 'sovereign', strftime('%Y-%m-%dT%H:%M:%S+00:00','now'), ?)")
                .bind(sid).bind(&user_id).bind(role).bind(text).bind(mode)
                .execute(&pool).await.map_err(|e| e.to_string())?;
        }
        sqlx::query(
            "UPDATE conversation_sessions SET last_active = strftime('%Y-%m-%dT%H:%M:%S+00:00','now'),
                 message_count = (SELECT COUNT(*) FROM conversation_messages m WHERE m.session_id = conversation_sessions.session_id)
             WHERE session_id = ?")
            .bind(sid).execute(&pool).await.map_err(|e| e.to_string())?;
    }

    let tags = match question_id.as_str() {
        "name_age" => vec!["onboarding".to_string(), "identity".to_string(), "personal".to_string()],
        "family" => vec!["onboarding".to_string(), "relationships".to_string(), "family".to_string()],
        "work" => vec!["onboarding".to_string(), "work".to_string(), "career".to_string()],
        "interests" => vec!["onboarding".to_string(), "interests".to_string(), "hobbies".to_string()],
        "goals" => vec!["onboarding".to_string(), "goals".to_string(), "aspirations".to_string()],
        "purpose" => vec!["onboarding".to_string(), "purpose".to_string(), "intentions".to_string()],
        _ => vec!["onboarding".to_string()],
    };

    let title = Some(format!("Onboarding: {}", question.split('.').next().unwrap_or(&question).trim()));

    if question_id == "name_age" {
        let (full_name, preferred_name, age) = extract_names_from_response(&answer);
        let mut profile = read_user_profile();
        if let Some(ref name) = full_name {
            profile["full_name"] = serde_json::Value::String(name.clone());
        }
        if let Some(ref name) = preferred_name {
            profile["preferred_name"] = serde_json::Value::String(name.clone());
        }
        if let Some(a) = age {
            profile["age"] = serde_json::Value::Number(serde_json::Number::from(a));
        }
        match write_user_profile(&profile) {
            Ok(_) => println!("[Onboarding] Saved name={:?} preferred={:?} age={:?}", full_name, preferred_name, age),
            Err(e) => eprintln!("[Onboarding] Failed to save user profile: {}", e),
        }
    }

    insert_memory(
        title,
        answer,
        Some("onboarding".to_string()),
        session_id.filter(|s| !s.is_empty()),
        Some(user_id),
        Some(tags),
        "onboarding".to_string(),
        true,
        false,
        None,
        None,
    ).await
}

/// Complete onboarding and return a summary
#[tauri::command]
pub async fn complete_onboarding(
    user_id: String,
    responses: serde_json::Value,
) -> Result<String, String> {
    println!("[Rust] complete_onboarding called for user: {}", user_id);

    let mut summary_parts = Vec::new();

    if let Some(name_age) = responses.get("name_age").and_then(|v| v.as_str()) {
        summary_parts.push(format!("Your identity: {}", name_age));
    }
    if let Some(family) = responses.get("family").and_then(|v| v.as_str()) {
        summary_parts.push(format!("Your family: {}", family));
    }
    if let Some(relationships) = responses.get("relationships").and_then(|v| v.as_str()) {
        summary_parts.push(format!("Important relationships: {}", relationships));
    }
    if let Some(interests) = responses.get("interests").and_then(|v| v.as_str()) {
        summary_parts.push(format!("What you care about: {}", interests));
    }
    if let Some(goals) = responses.get("goals").and_then(|v| v.as_str()) {
        summary_parts.push(format!("Your goals: {}", goals));
    }
    if let Some(purpose) = responses.get("purpose").and_then(|v| v.as_str()) {
        summary_parts.push(format!("How I can help: {}", purpose));
    }

    let summary = summary_parts.join("\n\n");

    println!("[Rust] ✅ Onboarding complete - stored {} responses", summary_parts.len());

    tokio::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

        println!("[Onboarding] 🔗 Starting relationship detection for onboarding memories...");

        let db_url = crate::db::get_db_url();
        let db_pool = match sqlx::SqlitePool::connect(&db_url).await {
            Ok(pool) => pool,
            Err(e) => {
                eprintln!("[Onboarding] ⚠️ Failed to connect to database: {}", e);
                return;
            }
        };

        let onboarding_memories: Vec<crate::memory::Memory> = match sqlx::query_as::<_, crate::memory::Memory>(
            "SELECT * FROM memories WHERE user_id = ? AND namespace = 'onboarding' ORDER BY created_at DESC LIMIT 10"
        )
        .bind(&user_id)
        .fetch_all(&db_pool)
        .await {
            Ok(memories) => memories,
            Err(e) => {
                eprintln!("[Onboarding] ⚠️ Failed to fetch onboarding memories: {}", e);
                db_pool.close().await;
                return;
            }
        };

        println!("[Onboarding] Found {} onboarding memories to analyze", onboarding_memories.len());

        let embedding_rows: Vec<(i32, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT id, embedding FROM memories WHERE user_id = ? AND namespace = 'onboarding'"
        )
        .bind(&user_id)
        .fetch_all(&db_pool)
        .await
        .unwrap_or_default();

        let embedding_map: std::collections::HashMap<i32, Vec<f32>> = embedding_rows
            .into_iter()
            .filter_map(|(id, blob)| blob.map(|b| (id, crate::memory::blob_to_f32_pub(&b))))
            .collect();

        for memory in &onboarding_memories {
            if memory.link_count > 0 {
                continue;
            }

            if let Some(embedding_vec) = embedding_map.get(&memory.id) {
                let embedding_vec = embedding_vec.clone();
                let similar_memories = match crate::memory::vector_search(
                    &db_pool,
                    embedding_vec.clone(),
                    Some(&user_id),
                    None,
                    None,
                    10
                ).await {
                    Ok(mems) => mems,
                    Err(e) => {
                        eprintln!("[Onboarding] ⚠️ Vector search failed for memory {}: {}", memory.id, e);
                        continue;
                    }
                };

                let candidates: Vec<&crate::memory::Memory> = similar_memories.iter()
                    .filter(|m| m.id != memory.id && m.similarity.unwrap_or(0.0) > 0.5)
                    .collect();

                if candidates.is_empty() {
                    continue;
                }

                println!("[Onboarding] Memory {} has {} relationship candidates (taking top 3)", memory.id, candidates.len());

                let mut created_count = 0;
                for candidate in candidates.iter().take(3) {
                    let link_result = sqlx::query(
                        "INSERT INTO memory_links (from_memory_id, to_memory_id, relationship_type, strength, created_at)
                         VALUES (?, ?, ?, ?, datetime('now'))
                         ON CONFLICT (from_memory_id, to_memory_id) DO NOTHING"
                    )
                    .bind(memory.id)
                    .bind(candidate.id)
                    .bind("related")
                    .bind(candidate.similarity.unwrap_or(0.7))
                    .execute(&db_pool)
                    .await;

                    if let Ok(result) = link_result {
                        if result.rows_affected() > 0 {
                            created_count += 1;
                            println!("[Onboarding] ✅ Created relationship: {} -> {} (similarity: {:.2})",
                                memory.id, candidate.id, candidate.similarity.unwrap_or(0.0));
                        }
                    }
                }

                if created_count > 0 {
                    let _ = sqlx::query(
                        "UPDATE memories SET link_count = link_count + ? WHERE id = ?"
                    )
                    .bind(created_count as i32)
                    .bind(memory.id)
                    .execute(&db_pool)
                    .await;

                    println!("[Onboarding] ✅ Updated link_count for memory {} (+{})", memory.id, created_count);
                }
            } else {
                println!("[Onboarding] ⚠️ Memory {} has no embedding, skipping", memory.id);
            }
        }

        db_pool.close().await;
        println!("[Onboarding] 🏁 Relationship detection complete");
    });

    Ok(summary)
}

/// Zynkbot's knowledge of itself, recalled for any question that names it (lib.rs
/// is_query_about_zynkbot). Checked against the code on 2026-12-21 (before that on 2026-10-25); "Settings" became
/// "System Controls" in the ui-redo, voice shipped, memories are facts now, the public
/// links were missing (Matt asked for the repo link and got "I don't have one").
pub fn system_memories() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Zynkbot Identity",
            "I am Zynkbot, a local-first AI companion with persistent memory, built by Matthew Skillman at ContainAI. My memory, device sync and file sharing run on your own devices with no company server in the middle. You choose the model that answers: a cloud model through your own API key (the provider sees that conversation), or a model file that runs on the device itself, where nothing leaves. I believe in user privacy, data ownership and transparent memory management."
        ),
        (
            "Public links and project status",
            "Zynkbot's source code is public, and the app is free for personal, internal business, nonprofit, educational, research and humanitarian use; the license is in the repository. Source code and documentation: https://github.com/MSkill1/zynkbot . Downloads for Linux, Windows and Android: https://github.com/MSkill1/zynkbot/releases . A 90-second demo of contradiction detection and four-device sync: https://www.youtube.com/shorts/VDSyvSMLUo0 . Website: https://containai.ai . Zynkbot is in beta; version 1.0 is planned for early 2027. Project contact: matt@containai.ai."
        ),
        (
            "Memory System",
            "After each message, I pull out the facts worth keeping (up to eight per message with a cloud model, up to three with a model on the device), each with a short title and, when stated, the date it happened, and store them in a local SQLite database with embeddings for recall. A memory is one fact, kept with what you said; the conversation itself is kept in History on your device. Facts from one message are linked to each other; I also detect relationships between memories (related, contradicts, updates, resolves) and show a card when a new fact conflicts with or updates an older one. On the card you can keep the new one, keep both, undo a replacement, or resolve it with an explanation. Start a message with 'Remember:' and I store the rest word for word. Recall combines semantic similarity with matching on the names in your question."
        ),
        (
            "Core Features",
            "My main features: the Memory Manager for viewing, editing and deleting every stored memory, with an About me report; Ensemble Mode for a consensus answer from several models; the Knowledge Base for your own documents, searched when you ask; ZynkSync for one memory across your own devices; ZynkLink and ZChat for files and chat with other people's Zynkbots; kits (To-do, Grocery, Kitchen, Scanner) and the Diet snap-in for everyday lists, cooking and a food log; my own timers, alarms and stopwatch; weather for any place without a model; voice dictation, the 'Hey Zynk' wake word and spoken replies; and a problem report you can send from inside the app. The kits open with the Kits & snap-ins button by the message box; everything else is under System Controls."
        ),
        (
            "Model Support",
            "I work with cloud models through your own API keys (Anthropic Claude, OpenAI GPT, xAI Grok, Mistral) and with a custom or Ollama server you run yourself. I can also run a model file on the device itself, a computer or a phone, offline, with nothing leaving the device; the Zynkbot model, Sophro, is made for this and downloads from System Controls → Current Model. Pick the model on that same page, where the keys live too. On a phone, Ensemble Mode uses the cloud models only."
        ),
        (
            "Privacy and Control",
            "Everything I know about you is stored in a SQLite database on your device: no account is needed, and nothing is kept on a server unless you choose a backup. A cloud model you choose receives the conversation you have with it; a model on the device receives nothing from outside. You have complete control: view all memories in the Memory Manager, edit any memory to correct a mistake, delete what you do not want kept, and keep a backup that is encrypted before it leaves your device, with a key that stays on your own devices. Zynk Backup, where ContainAI keeps that backup for you, is not open yet. Beta testers can use it now for free: the sign-in is in the Memory Manager, under Storage. I only know what you share with me."
        ),
        (
            "Ensemble Mode",
            "Ensemble Mode runs your question through several models at once and synthesizes their answers, pointing out where they agree, where they are unsure and where they differ. It can run a web search when a question needs current information. It needs at least two models. On a phone they must be cloud models; on a computer, models on the computer can take part too. It is not available in Child mode. It opens from System Controls → Advanced."
        ),
        (
            "ZynkSync — Device Memory Sync",
            "ZynkSync gives your own phones and computers one memory: what you tell one, the others know. Devices pair once with a code and sync over your own network; nothing goes through a server. The Chat button in ZynkSync sends a note or a password from your phone to your computer. Set it up under System Controls → ZynkSync."
        ),
        (
            "ZChat — Device Messaging",
            "ZChat is private chat between your Zynkbot and another person's, after you have linked through ZynkLink by exchanging a code. Messages travel directly between the two devices and are stored locally; no external server is involved. Open it from the ZynkLink panel by tapping the linked device's name."
        ),
        (
            "ZynkLink — File and Model Sharing",
            "ZynkLink shares files and model files directly between linked devices, with no cloud storage: yours, or another person's. On Android, Zynkbot appears as a shared drive in the Files app; anything put there can be seen by linked devices, and a model file shared this way can be installed from the file list with '→ Models'. Files can also go straight into the Knowledge Base. Either side can unlink at any time. It is under System Controls → Advanced → ZynkLink."
        ),
        (
            "Containment Modes",
            "Zynkbot has five containment modes, chosen by you on the System Controls list: Sovereign (the default: warnings only), Guardian (blocks dangerous content), Child (the strongest filtering; it needs an OpenAI key), Witness (no filtering, for research and debugging) and HIPAA (not certified as HIPAA compliant: it refuses a message that holds an identifier such as a phone number, keeps no memories and no conversation history, declines diagnostic or dosing advice, and switches kits, snap-ins and OpenAI's voice off). You choose the mode, not a corporation."
        ),
        (
            "Snap-Ins",
            "Snap-ins are workspaces for one kind of work, built on my memory and knowledge base. The first one, Diet, is under System Controls → Snap-ins. Snap-ins for therapists, legal work and journalists are planned for after version 1.0, and an early demo of a therapist journal can be tried on the same page."
        ),
        (
            "Voice Input",
            "I take voice in three ways. Dictation types what you say into the message box, offline through Vosk on the device, or through OpenAI if you have an OpenAI key and choose it. On Android, the 'Hey Zynk' wake word lets you ask a question hands-free, one question per wake, with the answer spoken; the phone listens for those two words on the device itself, and the wake word comes back after the phone restarts. Spoken replies can be turned on for typed messages too; in the app they use OpenAI's voice, so the text of the reply goes to OpenAI. Everything is on the Voice page under System Controls. In HIPAA mode dictation always runs on the device and replies are not read aloud in the app."
        ),
        (
            "The Android app",
            "On a phone I am installed from the APK on the releases page (https://github.com/MSkill1/zynkbot/releases); I am not on the Play Store yet. I run on stock Android and on GrapheneOS. Running a model on the phone itself needs a model file (Sophro, the Zynkbot model, about 2.4 GB) and about 3 GB of free memory while it answers; cloud models need only your key. Phone-only features: the 'Hey Zynk' wake word with spoken answers, the Zynkbot shared drive in the Files app, photos from the camera or gallery as attachments, and timers and alarms that ring with the phone asleep. The desktop app (Linux and Windows) has the same memory, sync, knowledge base and chat; phone and desktop share one memory through ZynkSync."
        ),
        (
            "Getting started",
            "First steps: System Controls → Getting Started offers the Einstein demo, which loads 67 of Einstein's memories so you can see how memory and relationships work (it loads only while I hold nothing of your own; clear them in the Memory Manager afterwards), and a five-minute onboarding in which I ask a few questions and remember the answers. Then just talk: tell me what you cooked tonight and ask tomorrow what to make. The Memory Manager, a line in System Controls, shows everything I kept, with an About me report that reads it all back. The Report button at the top of System Controls builds a problem report, with your conversation only if you check the box. Each section of System Controls explains itself the first time you open it, and keeps a 'What is this?' link after. Most windows also have a Tour button that plays a short tour of that window."
        ),
        (
            "Timers, alarms, stopwatch and weather",
            "I run my own timers and alarms: say or type 'set a timer for ten minutes' or 'set an alarm for 7:30 AM', and it rings with the phone asleep or the app closed, says what it is, and rings for 30 seconds unless stopped. 'Check timer', 'cancel timer', 'cancel the ten minute timer', 'check alarms' and 'cancel alarm' work by voice; several can run at once, each shown above the message box with Cancel. 'Start stopwatch', 'stop stopwatch', 'reset stopwatch' and 'check stopwatch' run my stopwatch. Ask for the weather anywhere ('weather in Boston tomorrow') and I answer from Open-Meteo without a model; with no place named I use your home town from memory."
        ),
    ]
}

/// One stamp for the whole set of texts above: a SHA-256 over every title and text. Stored
/// in app_settings as `system_memories_version` (a key that stays on the device). While it
/// matches, the texts in the database are the ones this build carries.
pub fn system_memories_stamp() -> String {
    use sha2::{Digest, Sha256};
    let texts = system_memories();
    let mut h = Sha256::new();
    for (title, text) in &texts {
        h.update(title.as_bytes());
        h.update([0u8]);
        h.update(text.as_bytes());
        h.update([0u8]);
    }
    format!("{}:{:x}", texts.len(), h.finalize())
}

/// What the start does about the texts in the database.
#[derive(Debug, PartialEq)]
pub enum SeedStep {
    /// The texts there are this build's: nothing to do.
    Keep,
    /// None are there: write them.
    Write,
    /// Some are there, too few or from another build: take them out and write this build's.
    Replace,
}

/// `existing`: how many built-in texts the database holds. `stored`: the stamp kept when
/// they were last written, if any. Until 2026-12-21 only the count was looked at, so a
/// copy that had its texts kept them for ever: a sentence corrected in a later build
/// reached new installs and no one else (Matt asked what that meant, then said yes).
pub fn seed_step(existing: i64, expected: i64, stored: Option<&str>, stamp: &str) -> SeedStep {
    if existing == 0 { return SeedStep::Write; }
    if existing >= expected && stored == Some(stamp) { return SeedStep::Keep; }
    SeedStep::Replace
}

/// Seed system memories about Zynkbot (called on first run)
#[tauri::command]
pub async fn seed_system_memories() -> Result<String, String> {
    println!("[System] 🌱 Seeding system memories...");

    let db_url = crate::db::get_db_url();
    let db_pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let existing_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM memories WHERE namespace = '_zynkbot'"
    )
    .fetch_one(&db_pool)
    .await
    .map_err(|e| format!("Failed to check existing system memories: {}", e))?;

    let system_memories = system_memories();
    let expected_count = system_memories.len() as i64;   // 12 until 2026-10-25, 16 since
    let stamp = system_memories_stamp();
    // A stamp that cannot be read counts as none: the texts are then written again.
    let stored: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'system_memories_version'")
        .fetch_optional(&db_pool).await.unwrap_or(None);

    match seed_step(existing_count, expected_count, stored.as_deref(), &stamp) {
        SeedStep::Keep => {
            println!("[System] ✅ System memories already exist ({}), skipping seed", existing_count);
            db_pool.close().await;
            return Ok(format!("System memories already exist ({} memories)", existing_count));
        }
        SeedStep::Replace => {
            println!("[System] 🔄 System memories outdated ({}/{}, or from another build), re-seeding...", existing_count, expected_count);
            sqlx::query("DELETE FROM memories WHERE namespace = '_zynkbot'")
                .execute(&db_pool)
                .await
                .map_err(|e| format!("Failed to clear stale system memories: {}", e))?;
        }
        SeedStep::Write => {}
    }


    println!("[System] Creating {} system memories...", system_memories.len());

    let mut created_count = 0;
    for (title, content) in &system_memories {
        match insert_memory(
            Some(title.to_string()),
            content.to_string(),
            Some("system".to_string()),
            None,
            Some("system".to_string()),
            Some(vec!["system".to_string(), "zynkbot".to_string(), "identity".to_string()]),
            "_zynkbot".to_string(),
            false,
            false,
            None,
            None,
        ).await {
            Ok(memory_id) => {
                println!("[System] ✅ Created system memory: {} (id: {})", title, memory_id);
                created_count += 1;
            }
            Err(e) => {
                eprintln!("[System] ⚠️ Failed to create system memory '{}': {}", title, e);
            }
        }
    }

    // Kept only when every text was written: with one missing, the next start writes them again.
    if created_count == system_memories.len() {
        if let Err(e) = sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES ('system_memories_version', ?, datetime('now')) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
            .bind(&stamp).execute(&db_pool).await {
            eprintln!("[System] ⚠️ Could not keep the stamp of the system memories: {}", e);
        }
    }

    db_pool.close().await;

    println!("[System] 🏁 System memory seeding complete - created {}/{} memories", created_count, system_memories.len());

    Ok(format!("Created {} system memories", created_count))
}

/// The user guides shipped inside the app and indexed under the `_system` knowledge-base
/// user, so a question about Zynkbot itself can be answered from the actual guides
/// (Matt, 2026-10-26). Embedded at build time: the same bytes on desktop and Android, no
/// resource or asset plumbing. Curated: user-facing guides only, no architecture or
/// developer documents, no roadmap or issue list.
pub const SHIPPED_GUIDES: &[(&str, &str)] = &[
    ("ANDROID_USER_GUIDE.md", include_str!("../../../../docs/ANDROID_USER_GUIDE.md")),
    ("FEATURES.md", include_str!("../../../../docs/FEATURES.md")),
    ("NETWORKING_FEATURES.md", include_str!("../../../../docs/NETWORKING_FEATURES.md")),
    ("ENSEMBLE_MODE.md", include_str!("../../../../docs/ENSEMBLE_MODE.md")),
    ("MODELS.md", include_str!("../../../../docs/MODELS.md")),
    ("OLLAMA_GUIDE.md", include_str!("../../../../docs/OLLAMA_GUIDE.md")),
    ("LINUX_INSTALLATION_GUIDE.md", include_str!("../../../../docs/LINUX_INSTALLATION_GUIDE.md")),
    ("WINDOWS_INSTALLATION_GUIDE.md", include_str!("../../../../docs/WINDOWS_INSTALLATION_GUIDE.md")),
    ("INSTALLATION_TROUBLESHOOTING.md", include_str!("../../../../docs/INSTALLATION_TROUBLESHOOTING.md")),
    ("personal_snap_ins.md", include_str!("../../../../docs/snap_ins/personal_snap_ins.md")),
    ("professional_snap_ins.md", include_str!("../../../../docs/snap_ins/professional_snap_ins.md")),
];

/// One stamp for the whole shipped set: a SHA-256 over every name and text. Stored in
/// app_settings as `system_docs_version`; when it matches, nothing is copied or indexed.
pub fn shipped_guides_stamp() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (name, text) in SHIPPED_GUIDES {
        h.update(name.as_bytes());
        h.update([0u8]);
        h.update(text.as_bytes());
        h.update([0u8]);
    }
    format!("{}:{:x}", SHIPPED_GUIDES.len(), h.finalize())
}

/// Write the shipped guides into `<data>/knowledge_base/_system/` and index them, once per
/// shipped set. Safe to call at every start: it compares the stamp first. Runs the local
/// embedding model (not the chat model) over a few hundred chunks, so the caller runs it
/// off the start-up path.
#[tauri::command]
pub async fn index_system_documentation() -> Result<String, String> {
    let db_url = crate::db::get_db_url();
    let db_pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Database connection failed: {}", e))?;

    let stamp = shipped_guides_stamp();
    let current: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'system_docs_version'")
        .fetch_optional(&db_pool).await.map_err(|e| format!("Failed to read system_docs_version: {}", e))?;
    let indexed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM kb_documents WHERE user_id = '_system' AND status = 'indexed'")
        .fetch_one(&db_pool).await.map_err(|e| format!("Failed to count system docs: {}", e))?;
    if current.as_deref() == Some(stamp.as_str()) && indexed == SHIPPED_GUIDES.len() as i64 {
        db_pool.close().await;
        return Ok(format!("Built-in guides already indexed ({} documents)", indexed));
    }
    println!("[System KB] Built-in guides outdated or missing ({} indexed, stamp {}): copying and indexing {}",
        indexed, if current.is_some() { "differs" } else { "absent" }, SHIPPED_GUIDES.len());

    let folder = kb_rag::get_kb_folder_path("_system")?;

    // Drop whatever an earlier shipped set left behind (its names may differ).
    let old: Vec<String> = sqlx::query_scalar("SELECT file_path FROM kb_documents WHERE user_id = '_system'")
        .fetch_all(&db_pool).await.unwrap_or_default();
    for path in old {
        if let Err(e) = kb_rag::remove_document_index(&db_pool, "_system", &path).await {
            eprintln!("[System KB] could not drop old guide {}: {}", path, e);
        }
    }
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let keep = SHIPPED_GUIDES.iter().any(|(n, _)| entry.file_name().to_str() == Some(n));
            if !keep { let _ = std::fs::remove_file(entry.path()); }
        }
    }

    let mut indexed_count = 0usize;
    let mut errors = Vec::new();
    for (name, text) in SHIPPED_GUIDES {
        let path = folder.join(name);
        if let Err(e) = std::fs::write(&path, text) {
            errors.push(format!("{}: write failed: {}", name, e));
            continue;
        }
        let path_str = match path.to_str() { Some(p) => p.to_string(), None => { errors.push(format!("{}: bad path", name)); continue; } };
        match kb_rag::index_document(&db_pool, "_system", &path_str, None).await {
            Ok(_) => indexed_count += 1,
            Err(e) => errors.push(format!("{}: {}", name, e)),
        }
    }

    if errors.is_empty() {
        sqlx::query("INSERT INTO app_settings (key, value, updated_at) VALUES ('system_docs_version', ?, datetime('now')) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
            .bind(&stamp).execute(&db_pool).await.map_err(|e| format!("Failed to store system_docs_version: {}", e))?;
    }
    db_pool.close().await;

    let result = if errors.is_empty() {
        format!("Indexed {} built-in guides", indexed_count)
    } else {
        format!("Indexed {}/{} built-in guides; will retry next start. Errors: {}", indexed_count, SHIPPED_GUIDES.len(), errors.join("; "))
    };
    println!("[System KB] {}", result);
    Ok(result)
}

#[cfg(test)]
mod shipped_guides_tests {
    use super::*;

    #[test]
    fn shipped_guides_are_distinct_and_non_empty() {
        let mut names: Vec<&str> = SHIPPED_GUIDES.iter().map(|(n, _)| *n).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SHIPPED_GUIDES.len(), "duplicate guide name");
        for (name, text) in SHIPPED_GUIDES {
            assert!(text.split_whitespace().count() > 100, "{name} is too short to be a guide");
        }
    }

    #[test]
    fn stamp_names_the_count_and_is_stable() {
        let a = shipped_guides_stamp();
        assert!(a.starts_with(&format!("{}:", SHIPPED_GUIDES.len())));
        assert_eq!(a, shipped_guides_stamp());
    }
}

#[cfg(test)]
mod system_memories_tests {
    use super::*;

    #[test]
    fn the_texts_are_sixteen_with_distinct_titles_and_none_is_empty() {
        let texts = system_memories();
        assert_eq!(texts.len(), 16);
        let mut titles: Vec<&str> = texts.iter().map(|(t, _)| *t).collect();
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), 16, "two texts share a title");
        for (title, text) in &texts {
            assert!(text.split_whitespace().count() > 20, "{title} is too short to say anything");
        }
    }

    #[test]
    fn the_stamp_names_the_count_and_is_the_same_each_time() {
        let a = system_memories_stamp();
        assert!(a.starts_with("16:"));
        assert_eq!(a, system_memories_stamp());
    }

    // Matt, 2026-12-21: three sentences he had approved were in the build and reached no
    // device that already had Zynkbot.
    #[test]
    fn a_copy_with_texts_from_another_build_gets_this_builds_once() {
        let now = system_memories_stamp();
        // An installed copy from before the stamp existed: sixteen texts, no stamp.
        assert_eq!(seed_step(16, 16, None, &now), SeedStep::Replace);
        // That start keeps the stamp, and every later start leaves the texts alone.
        assert_eq!(seed_step(16, 16, Some(&now), &now), SeedStep::Keep);
        // A later build with a corrected sentence carries another stamp.
        assert_eq!(seed_step(16, 16, Some("16:the-stamp-of-an-older-build"), &now), SeedStep::Replace);
    }

    #[test]
    fn a_new_copy_writes_them_and_a_short_set_is_written_again() {
        let now = system_memories_stamp();
        assert_eq!(seed_step(0, 16, None, &now), SeedStep::Write);
        // A stamp left behind by texts that are gone does not hold the new ones back.
        assert_eq!(seed_step(0, 16, Some(&now), &now), SeedStep::Write);
        // One text could not be written at the last start (a busy database): all again.
        assert_eq!(seed_step(15, 16, None, &now), SeedStep::Replace);
        assert_eq!(seed_step(15, 16, Some(&now), &now), SeedStep::Replace);
        // More than this build carries, under its stamp: left alone, as before.
        assert_eq!(seed_step(17, 16, Some(&now), &now), SeedStep::Keep);
    }
}

/// Load the Einstein demo (src/einstein_demo.rs): the memories, their named things,
/// embeddings and the links between them, written as the memory system writes them.
#[tauri::command]
pub async fn apply_einstein_seed(user_id: String) -> Result<serde_json::Value, String> {
    println!("[Einstein] Loading the Einstein demo for user: {}", user_id);
    let db_url = crate::db::get_db_url();
    let pool = sqlx::SqlitePool::connect(&db_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;
    let (memories, links) = crate::einstein_demo::load(&pool, &user_id).await?;
    pool.close().await;

    let profile_path = crate::db::get_user_profile_path();
    let profile = serde_json::json!({
        "full_name": "Albert Einstein",
        "preferred_name": crate::einstein_demo::NAME,
        "demo_persona": true
    });
    if let Ok(json) = serde_json::to_string_pretty(&profile) {
        std::fs::write(&profile_path, json).ok();
        println!("[Einstein] Wrote user_profile.json with Einstein persona");
    }
    println!("[Einstein] ✅ Loaded {} memories and {} links", memories, links);
    Ok(serde_json::json!({
        "success": true,
        "loaded_count": memories,
        "relationships_created": links,
        "message": format!("Einstein loaded: {} memories, {} links", memories, links)
    }))
}
