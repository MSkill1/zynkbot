# Zynkbot Networking Features (v0.9.7)

**Local-first, privacy-preserving networking across your devices**

Zynkbot's networking features enable device-to-device communication, memory synchronization, file sharing, and *potentially* distributed LLM inference—all without cloud dependency or third-party servers.

---

## Overview

Zynkbot provides three core networking capabilities:

1. **ZynkSync** - Memory synchronization across your devices
2. **ZynkLink** - File sharing between paired devices
3. **ZChat** - Direct device-to-device messaging

All features work over any shared local network (home WiFi, office LAN, or mobile hotspot) and maintain Zynkbot's privacy-first philosophy.  Developing these networking features was necessary to accomplish Zynkbots goals of maintaining a consistent experience across devices, the ability to function offline in inhospitable physical or political environments, and it enables the potential development of features such as Child mode - where a parent's Zynkbot might need to interact with a child's.

---

## 🔄 ZynkSync: Cross-Device Memory Synchronization

**Sync YOUR memories across YOUR devices (laptop, desktop, phone)**

### What It Does

- Keeps memories, conversation history, memory links and API keys the same on every device you have paired
- Works while devices come and go: a device that was off gets everything it missed when it comes back
- Runs on your local network only; nothing goes through a server

### One conversation across devices (October 2026)

Whichever device you wrote to last, that thread is known on all of your paired devices, but since 2026-11-12 no device puts it on screen by itself (tester Mike found a thread from another device appearing on open unwelcome). The app opens to an empty conversation with one line at the top, "▶ Continue: <title>", naming that thread; tap it to carry on there, or just send a message and the line goes away. A thread that is on screen is refreshed when it is continued on another device. Old threads stay in History and can be reopened at any time.

### How It Works (since the outbox rebuild, October 2026)

Every row that sync cares about — a memory, a conversation thread, a message, a memory link, a key — has a **name** (`sync_id`) that is the same on every device. Whenever one of those rows is added, changed or deleted, a database trigger adds one line to a **queue** (`sync_outbox`): which table, which name, what happened.

Once a minute, each device **drains** its queue to every paired device: it reads the queued rows, loads each one fresh from the database with every column, and sends a batch of at most 300 rows. The receiving device applies the batch by name — add, update or delete — and answers with how far it got. Only then does the sender move that device's **cursor** forward. A device that is off simply has a longer queue waiting; a device that has been away longer than a week, or that has never synced with this one, is sent the live tables instead, in 300-row slices, and the queue takes over from there.

The receiving device sets a flag (`sync_suppress`) while it applies a batch so the triggers do not queue the arriving rows back to the sender. A row that arrives under a name the receiver has never seen is first matched against what it already holds — a memory by its text, a message by its thread, speaker, second and text — and adopts the incoming name; this is how copies that existed on two devices before the rebuild became one, and it stays on: two memories with the same text are one memory.

**Edits** keep their name, so the other devices update their copy; the newest `updated_at` wins. **Deletions** are queued like any change and delivered when the device is reachable; a memory's deletion also records a tombstone, so a stale copy never comes back. A conversation thread deleted on one device is closed on every other device where it was open, with a short notice on that device. **Keys** (the API keys and the backup key) are rows too: a device gets all of them on first contact, and the newest value per key wins — saving a key in Settings or pressing *Push to all devices* stamps it with the current time.

### Identity and addresses

A device *is* its TLS certificate and device id; its IP address is only where it was last seen. Every message names the device it is for, and a device that is not that device refuses it. A device whose address changed (GrapheneOS gives the Pixel a new one on every Wi-Fi connection) is corrected on its peers by its first request. A backup holds memories, not the device's identity: a phone that is wiped and reinstalled is a new device and pairs again by code, and its old record on the peers shows as "(old)" (the identity-in-backup design of 2026-10-02 was withdrawn on 2026-10-08, KI-092). Nothing is ever guessed from a name or an address.

### Conflict Resolution

**Rows (automatic):** the same row changed on two devices resolves by newest `updated_at`; a deletion wins over a stale copy through the tombstone.

**Meaning (user choice):** when the assistant detects two memories that contradict each other, it asks you — keep old, keep new, not a contradiction, keep both as contradictory, or keep both with an explanation. The outcome is itself a change that syncs. Location: `ConflictResolutionModal.jsx`.

### Setup

1. Open **System Controls → ZynkSync** on both devices
2. On Device 1, tap **Generate Code**. It shows the device's address (port 57963) and a 6-digit code. The device whose memories you want to keep should be the one that generates the code
3. On Device 2, in System Controls → ZynkSync, tap **Enter Code from Another Device** (or **Enter IP:Code**) and enter Device 1's address and the 6-digit code
4. Tap **Join Network** and confirm
5. The new device receives everything in 300-row slices sent a second apart (a few thousand rows take under a minute); from then on a change is sent within seconds of being made (the loop wakes when the outbox grows), with a 60-second cycle as the safety net for devices that were unreachable

### Implementation

- **Backend**: `zynkbot_rust/src-tauri/src/sync_outbox.rs` (queue, drain, receiver, keys) and `zynksync.rs` (service, pairing, routes)
- **Routes**: `/api/zynksync/outbox` (a batch in) and `/api/zynksync/outbox/pull` (a request to be drained to), both behind mutual TLS with pinned certificates
- **Tables**: `sync_outbox`, `sync_outbox_cursor` (how far each peer has been sent), `sync_inbox_cursor` (how far this device has heard from each peer), `sync_suppress`, `sync_secrets`; `sync_id` columns on memories, sessions, messages and memory links (migrations 0013–0016)
- **Retention**: queued rows every peer has acknowledged are pruned; anything older than 7 days is dropped
- **Tests**: `sync_harness_tests.rs` (two real services in one process), `sync_outbox_tests.rs` (the triggers); see `docs/TESTING.md`

### What sync does not yet carry

Memory entities (`memory_entities`, the per-memory named things) and the knowledge base. Each device builds its own.

---

## 📁 ZynkLink: Device-to-Device File Sharing

**Share files and directories between paired Zynkbot devices**

### What It Does

- Share local folders with other paired devices
- Browse and download files from remote devices
- **Download files directly into your Zynkbot's knowledge base**
- No cloud storage required

### Key Features

- ✅ **Show a folder to your linked devices**: each device lets the others look into a folder of its files. The pages name a folder by whose files are in it: **Files from this device**, and **Files from** a linked device's name, for example "Files from Dad's phone" (2026-12-09; "share folder" had been read as one folder that two people both held)
- ✅ **Browse Files**: See files from paired devices in real-time
- ✅ **Save…**: pull a file from a linked device to a place of your choosing
- ✅ **→ KB**: send a shared document straight into your knowledge base
- ✅ **Your own folder is yours to tidy**: in "Open Files from this device" each file has **Move…** (desktop: choose where it goes; Android: the system picker) and **Remove**, which asks first and cannot be undone. On Android the same view has **+ Add Files**.
- ✅ **Another device's files are read-only**: from another device you can **Save…** a file to a place of your choosing or send a document straight to the knowledge base (**→ KB**); a model file offers "Add to my models". Nothing you do there changes the other device.
- ✅ **Sort**: Name, Size or Newest, shown when a folder has more than one file; the choice is kept on that device.
- ✅ **Security**: Path traversal protection, SHA256 file hashing
- ✅ **Refresh**: the Refresh button shows "Refreshing..." and then "✓ Refreshed". A file added to a folder that is shown appears on the other devices at their next Refresh

### Knowledge Base Integration

**Key Feature:** When browsing files from paired devices, you can download them directly to your Zynkbot's knowledge base with one click. This means:

- Shared documents instantly become part of your AI's context
- Your Zynkbot can answer questions about shared files immediately
- No manual import process: tap **→ KB** beside the file
- Files are indexed and embedded automatically
- After the transfer the file shows "Indexing n / N chunks" until it can be asked about. Replies may be slow until this finishes
- Great for team collaboration, family document sharing, or syncing research papers

**UI Location:** beside each file from a linked device are two buttons:
- **→ KB** (into the knowledge base, indexed automatically)
- **Save…** (to a place you choose)

A model file also offers **→ Models**, which adds it to your model list.

---

## You Don't Need a Router

Zynkbot networking requires only a shared local network — and a mobile hotspot counts. If one person enables a hotspot on their phone or laptop, any device that joins it is on the same local network and can pair with Zynkbot immediately.

**What this means in practice:**

- Two people in a location with no WiFi infrastructure can share files, sync memories, or message each other — one enables a hotspot, the other joins it, and they pair normally
- Field workers, journalists, aid workers, or researchers can link devices anywhere — no router, no internet, no IT department required
- Sharing a large local AI model (`.gguf` files are 2–8GB) between two laptops: hotspot, pair, ZynkLink transfer, done — nothing uploaded anywhere
- People caught in post-disaster or remote environments where internet is unavailable but local wireless still works

**Pairing over a hotspot is identical to pairing over a home network:**

1. Both devices connect to the same hotspot
2. Device A opens **System Controls → Advanced → ZynkLink** and taps **Generate Code**, which shows its address and a 6-digit code
3. Device B taps **Link to Device** on the same page and enters Device A's address and the code; a wrong or expired code is refused with "Invalid or expired pairing code"
4. Paired — file sharing and ZChat work immediately

The 6-digit code (5-minute expiry for ZynkLink, 10 minutes for ZynkSync) handles security so no additional setup is needed. The code is never sent: each device proves to the other that it knows it, and as they do the two exchange certificates. From then on a device serves its shared files only to a device that shows the certificate it linked with. Both devices need a Zynkbot of December 2026 or later; a link made by an older one has to be made again once.

**Current platform support:** Desktop (Windows and Linux) and Android (Phase 1 beta). All three features — ZynkSync, ZynkLink, and ZChat — are functional on Android. iOS is planned. Two phones can pair over a hotspot with no other hardware required.


### Use Cases

- Share documents between laptop and desktop
- Access work files from home computer
- Family photo/document sharing across devices
- Team collaboration: share research papers, code docs, reference materials
- Instant knowledge base updates from shared files

### Setup

1. **On the device that has the files**: System Controls → Advanced → ZynkLink → "Show a folder to your linked devices" (a phone has one folder already: "Files from this device")
2. Name the folder, pick it and tap Show
3. **On the other device**: open "Files from" the first device's name under "Files from linked devices"
4. Download files to custom location OR directly to knowledge base

### Security

- **Path Traversal Protection**: Validates all file paths to prevent `../` attacks
- **Read-Only Default**: Directories shared as read-only by default
- **Manifest Requirement**: Only scanned files are accessible
- **Pairing Required**: File sharing requires established ZynkLink pairing, checked by certificate on every request (not by anything the request says about itself)

### Implementation

- **Backend**: Pure Rust implementation (`zynkbot_rust/src-tauri/src/zynklink.rs`)
- **Frontend**: `ZynkLinkPanel.jsx` with KB integration
- **Protocol**: HTTPS/TLS-encrypted file serving
- **Storage**: Local SQLite tracking of shared directories
- **Database**: `zynk_linked_directories` and `zynk_file_manifest` tables

---

## 💬 ZChat: Device-to-Device Messaging

**Direct messaging between paired Zynkbot devices without cloud storage**

### What It Does

- Send text messages directly to any paired device
- Each message shows the time it was sent; the ZynkLink page shows how many are unread
- Dictation with the app's own microphone button (optional)
- Local storage on device (not cloud)

### Key Features

- ✅ **Direct Messages**: Text messaging to any paired device
- ✅ **Sent time and unread count**: each message shows when it was sent, and the ZynkLink page counts unread messages
- ✅ **Voice Input**: Optional voice dictation for message composition
- ✅ **Emoji Support**: Standard emoji picker included
- ✅ **Real-Time**: Messages appear instantly when devices are online (3-second polling)
- ✅ **Persistent**: Messages saved locally on device

### UI Features

**ZChatModal Component:**
- Opens per device from the ZynkLink page (another person's device) or from the **Chat** button on the ZynkSync page (your own synced devices)
- Scrollable message history
- Device name in modal title
- "You" vs remote device attribution
- Voice dictation button (🎤)
- Emoji picker (😊)
- Auto-scroll to bottom on new messages

### Use Cases

- Coordinate between family members' devices
- Team communication without Slack/Discord
- Private notes between your own devices
- Secure messaging for sensitive communications

### Message Delivery

**Sending:**
1. User types message or uses voice input
2. Message stored in local database
3. Immediate link attempt to target device
4. Delivery confirmation when received

**Receiving:**
- Frontend polls every 3 seconds when chat is open
- Background sync delivers messages instantly
- Messages marked as read when chat is opened

### Database Schema

```sql
CREATE TABLE zchat_messages (
    id UUID PRIMARY KEY,
    from_device_id UUID NOT NULL,
    to_device_id UUID NOT NULL,
    message_text TEXT NOT NULL,
    sent_at TIMESTAMP NOT NULL,
    delivered_at TIMESTAMP,
    read_at TIMESTAMP,
    user_id UUID NOT NULL
);
```

### Implementation

- **Backend**: Pure Rust async messaging (`zynkbot_rust/src-tauri/src/zchat.rs`)
- **Frontend**: React component (`zynkbot_rust/src/components/ZChatModal.jsx`)
- **Protocol**: Direct HTTPS delivery under the paired device's certificate (port 57963)
- **Storage**: Local SQLite (`zchat_messages` table)

---

## ☁️ Cloud Backup

**Encrypted backup and restore to a storage bucket you control**

Cloud backup is opened from Memory Manager and writes to an S3-compatible bucket (Cloudflare R2 is the tested target) configured under **Storage** in the Memory Manager, beside Backup and Restore, with `R2_ENDPOINT`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` and optionally `R2_BUCKET` (default `zynkbot-backups`). Each backup replaces a single object, `backup.enc`. <!-- added by Claude 2026-09-09, review -->

**Setting it up.** Storage has two buttons for it, there at any time (2026-12-08). **Play the introduction** shows ten short screens of words that turn by themselves: what the backup is, why to have one, and that the setup is done once; it plays by itself the first time Storage is opened on a device with nothing set up. Before version 1.0 the introduction is about Zynk Backup instead, which beta testers can use free: eight screens, and its last button opens the sign-in. On a device with nothing set up, the boxes for storage of your own and the Setup steps button are then under the line **Advanced: other storage**, in the same Storage section. **Setup steps** opens six written steps, one to a page, each with a button to the Cloudflare page it is about: make a free Cloudflare account, turn on R2 (Cloudflare takes you through a checkout; the first 10 GB a month are free), make a bucket with the name shown (a tap copies it), make an R2 API token with the permission **Object Read & Write**, paste the endpoint, Access Key ID and Secret Access Key into the boxes and Save, then back up and store the encryption key. The step you were on is kept while you are in the browser. A token that can only read cannot back up. Save tries the key with a two-byte write and says what Cloudflare refused, if anything, before the details are offered to your other devices. One bucket holds one person's backup: two people sharing a bucket would each replace the other's `backup.enc`.

**What is backed up:** your memories (everything except Zynkbot's own `_zynkbot` self-knowledge) with title, content, source type, session, namespace, sync and share flags, the raw entity blob, event type, original message text, creation time and embedding; and your conversation history, both the session list (including pinned state) and every message. Restore inserts what is not already present (memories matched by content, sessions by id, messages by session, time and role), regenerates an embedding for any memory that lacks one, clears any local deletion tombstones for restored memories so sync does not remove them again, and then pushes the restored memories to paired devices. <!-- added by Claude 2026-09-09, review -->

**The reminder.** Once a week, when backup storage is set up and memories have changed since the last backup, one line appears over the conversation ("Your memories were last backed up 9 days ago") with Back up now and Later. The date comes from the bucket, so a backup made on any device counts; Later quiets it for a week; a device without backup storage sees nothing.

**The encryption key.** The bundle is encrypted with AES-256-GCM under a 32-byte key kept as `backup.key` in the app's data directory. The key is generated at random the first time it is needed, and the UI asks you to confirm you have saved a copy; without the key a backup cannot be decrypted. Instead of a random key you can enter a **passphrase**: it is run through Argon2id with a fixed salt, so the same passphrase produces the same key on any device, which is how a backup is recovered on a fresh install. To use one: Memory Manager, Storage, **Show the key**, **Use passphrase instead**, type it twice, **Set Passphrase**. **Suggest one** under the first box (2026-12-09) offers five everyday words in plain text, since the boxes hide what is typed, with **Use it** to put them in both boxes and **Another** for five new ones. They come from the EFF's short word list (1,296 words; eleven are passed over, two look-alike pairs among them), picked with the system's random source: one passphrase in about 3.5 × 10^15. They are new words, so on a device being set up again the passphrase you already have is the one to type, and the window says so. That replaces the key on this device, the paired devices receive the new key at the next sync, and a backup made before it stays locked with the earlier key, so press Backup again. On a new device with no other device left to pair with: set up Storage, open the same window, type the same passphrase, then Restore. If you stored the long key instead (in a password manager or on paper), the same window takes it back: **I have a saved key**, paste or type the 64 characters, **Use this key**, then Restore (2026-12-09, KI-157). A key that either way replaces is kept once beside the new one as `backup.key.previous`, in case it was replaced by mistake on a device that already had backups. The key also travels with **Push to all devices** (below), so a paired device that receives your API keys receives the backup key too. <!-- added by Claude 2026-09-09, review -->

---

## Network Architecture

All networking features share common infrastructure:

### Device Pairing

- **6-digit pairing codes** (10 minutes for ZynkSync, 5 for ZynkLink)
- **Device registry** in local database (`zynk_devices` table)
- **Pairing relationships** (`zynk_device_pairings` table)
- **IP discovery** via user input

### Communication

- **Protocol**: HTTPS/TLS 1.3 encrypted communication
- **Port**: 57963 (ZynkSync/ZynkLink/ZChat)
- **Network**: Local network only (WiFi/LAN)
- **Security**: Pairing required, path validation

### Storage

- **Database**: Local SQLite for all metadata
- **Sync State**: Tracks what's been synced (`zynk_sync_state` table)
- **Messages**: Local storage only (`zchat_messages` table)
- **Files**: Local filesystem + manifest in database

---

## Security Considerations

### Current (v0.9.7)

- ✅ **TLS transport** for ZynkSync, ZynkLink, and ZChat LAN traffic.
- ✅ **mTLS device authentication for ZynkSync protected routes** — sync-paired devices present a certificate during the TLS handshake, and the server verifies it against the pinned certificate in the device database. This also protects the paired-desktop Ollama proxy and API-key propagation routes.
- ✅ **ZynkLink and its chat by certificate (since 10 December 2026)**: two devices that link exchange certificates, and every file, chat and unlink request must come under the linked device's certificate. A linked device is kept apart from a synced one: a link never opens the sync routes.
- ✅ **Pairing codes** that expire (10 minutes for ZynkSync, 5 for ZynkLink) for initial device introduction. ZynkSync pins the exchanged device certificate after pairing. The code itself is never sent: each device proves to the other that it knows it (a password-authenticated key exchange), and the certificates travel sealed under the key that gives. Both devices need a Zynkbot from the same side of 10 December 2026: a newer and an older one tell you which to update.
- ✅ **Local network only** — not exposed to internet
- ✅ **Path validation** prevents directory traversal in file transfers
- ✅ **Pairing required** for all network features
- ✅ **Independent trust relationships** — ZynkLink and ZynkSync are separate pairings. Unsyncing a device does not remove its ZynkLink pairing, and unlinking does not remove its ZynkSync pairing. Each can be revoked independently.
- ✅ **Ollama admin operations blocked** — paired devices may use inference and model discovery via the remote proxy; pull, push, create, copy, and delete are rejected.
- ✅ **Backup key rides with "Push to all devices"**: the API-key push on the Current Model page in System Controls appends the cloud-backup encryption key to the set it sends. On the receiving device the key is written as `backup.key` (never into `.env`) and marked as acknowledged, so that device can decrypt the shared backup instead of holding a random key of its own. The push route requires the sender's pinned certificate like every other protected route. <!-- added by Claude 2026-09-09, review -->

**Safe for:**
- Home networks
- Trusted local networks
- Private office networks

**NOT safe for:**
- Public WiFi
- Internet exposure
- Untrusted networks

### Future Enhancements

See [ROADMAP.md](ROADMAP.md) for planned security features:
- Audit logs for all network operations
- Network request size and concurrency limits
- Integrity verification for synced data
- OS keychain / Android Keystore for API key storage

---

## Troubleshooting

### ZynkSync Issues

**Devices can't connect:**
1. Verify both devices on same network
2. Check firewall allows port 57963
3. Confirm pairing codes match. A wrong or expired code is refused, and the joining device shows "Failed to join: Pairing failed: Invalid or expired pairing code"
4. Test ping between devices

**Commands to allow port 57963:**

**Windows:**
```batch
netsh advfirewall firewall add rule name="Zynkbot ZynkSync" dir=in action=allow protocol=TCP localport=57963
```

**Linux (UFW):**
```bash
sudo ufw allow 57963/tcp
```

**Linux (firewalld):**
```bash
sudo firewall-cmd --add-port=57963/tcp --permanent
sudo firewall-cmd --reload
```

### ZChat Not Delivering

**Possible causes:**
- Devices not paired
- Backend not running on remote device
- Network connectivity issue
- Firewall blocking port 57963

**Solution:**
1. Check that the devices are paired: System Controls → Advanced → ZynkLink for another person's device, System Controls → ZynkSync for your own
2. Verify backend running on both devices
3. Between your own devices an undelivered message is tried again every 30 seconds while the ZynkSync page says "Syncing automatically"; if it says "Paused", press **Sync Now**. To another person's device it goes out again with your next message

### Ensemble Mode Slow

**Possible causes:**
- Too many models selected (parallelizes, but coordinator waits for all)
- Slow API models (a large cloud model can take 5-10 seconds)
- Web search timeout (5 seconds)

**Solution:**
- Use fewer models (2-3 recommended)
- Mix fast local models with API models
- Check internet connection for web search

---

## Use Case Examples

### Example 1: Multi-Device Personal Use

**Setup:**
- Laptop for work
- Desktop at home
- Both running Zynkbot, paired via ZynkSync

**Configuration:**
- All memories sync automatically
- ZChat for notes between devices
- ZynkLink for file access

**Result:**
- Conversation history available on both devices
- Seamless continuity between work and home
- Offline-capable over home WiFi

### Example 2: Family File Sharing & Coordination

**Setup:**
- Parent's laptop
- Teen's desktop
- Both running Zynkbot, paired via ZynkLink

**What they use it for:**
- Teen shares homework documents with the parent's device via ZynkLink
- Parent downloads shared files directly into their Zynkbot's knowledge base to help review
- ZChat for quick coordination — works even if internet or cell service is temporarily out

**Result:**
- Teen shares a homework assignment; parent's Zynkbot can answer questions about it immediately
- Messages between devices go over the local network — no internet required
- Each person's memories remain private to their own device

### Example 3: Research Workflow

**Setup:**
- Researcher with laptop and desktop
- Multiple AI models available (local + API)

**Configuration:**
- ZynkSync keeps research notes synchronized
- ZynkLink for sharing datasets between devices
- Ensemble mode for fact-checking research findings

**Result:**
- Research notes on all devices
- Large datasets accessible via ZynkLink
- Multi-model verification prevents research errors
- Fact-checking with citations

---

## Platform Support

**Current (v0.9.7):**
- ✅ Windows 10/11
- ✅ Linux (Ubuntu, Arch, Fedora)
- ✅ Android (beta — APK via [GitHub Releases](https://github.com/MSkill1/zynkbot/releases/latest))
- ⚠️ macOS (not tested)

**Planned:**
- 📱 iOS (Tauri Mobile — planned)

---

## Performance

### ZynkSync

- **Sync timing**: a change is sent a few seconds after it is made (2-second poll of the outbox, up to 6 seconds to let a burst of edits settle); a 60-second cycle catches anything a device missed
- **Typical sync time**: Fast on a local network; varies by batch size and hardware
- **Network bandwidth**: ~10-50KB per memory (includes embeddings)

### ZynkLink

- **File transfer**: Depends on file size and network speed
- **Typical LAN speed**: 10-100 MB/s (WiFi 5/6)
- **No size limits**: Limited only by disk space
- **KB download**: Automatic indexing and embedding after download

### ZChat

- **Message latency**: 1-3 seconds (polling interval)
- **Bandwidth**: Negligible (~1KB per message)
- **Storage**: Unlimited (local SQLite)

---

## Related Documentation

- [README](../README.md) - Setup instructions
- [Database Schema](architecture_and_development/DATABASE_SCHEMA.md) - Database structure
- [Roadmap](ROADMAP.md) - Future networking features
- [Digital Resilience](DIGITAL_RESILIENCE.md) - Offline-first architecture
- [Project Vision](PROJECT_VISION.md) - ContainAI's mission

---

## License

Zynkbot networking features are part of Zynkbot and are source-available under
the Zynkbot Community Source License. Commercial distribution and commercial
services require a separate license.

See [LICENSE](../LICENSE) for full terms.
