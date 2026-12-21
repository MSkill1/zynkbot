import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import "../styles/AboutModal.css";
import ControlsPage from "./ControlsPage";

// A plain <a target="_blank"> does nothing inside the app window: the address has to be
// handed to the system browser (2026-11-10). The phone's own bridge is tried first.
async function openInBrowser(e, url) {
  e.preventDefault();
  try { if (window.AndroidPaths?.openUrl && window.AndroidPaths.openUrl(url)) return; } catch (_) {}
  try { await openUrl(url); } catch (_) { window.open(url, "_blank"); }
}

export default function AboutModal({ isOpen, onClose }) {
  // Which version this is, so a tester can say (2026-12-05: the app showed it nowhere).
  const [version, setVersion] = useState("");
  useEffect(() => {
    if (!isOpen) return;
    invoke("app_version").then(setVersion).catch(() => {});
  }, [isOpen]);
  if (!isOpen) return null;

  return (
    <ControlsPage icon="ℹ️" title="About" accent="#ffb86c" closeLabel="Close" zIndex={2000} onClose={onClose}>
      {/* The shared page shell (ui-redo, 2026-11-18). */}
        {version && <p className="about-version">Zynkbot version {version}</p>}
        {/* Where to write for help (Matt, 2026-12-19). */}
        <p className="about-help">
          For help, write to{' '}
          <a href="mailto:help@containai.ai" onClick={(e) => openInBrowser(e, 'mailto:help@containai.ai')}>help@containai.ai</a>.
        </p>
        {/* What Zynkbot is, in the words of the README's opening and of the tours (2026-12-19).
            Matt: the page "feels like it's a little different than the language of the rest
            of the project now". The list it replaces dated from the summer and said more than
            is true: that the database was stored "securely" (it is not encrypted by the app),
            that Zynkbot needs "zero trust in third parties" and that API calls "are not
            retained" (a cloud model's company gets the question and keeps it for a time). */}
        <div className="about-section">
          <h3>What Zynkbot is</h3>
          <p className="about-lead">An AI assistant whose memory and model live on your own devices, not on a company's servers.</p>
          <p className="about-lead"><strong>Free. The code is public.</strong> Anyone can read it, build it, and check for themselves what it does.</p>

          <div className="feature-item">
            <strong>It remembers you, on your own device.</strong>
            <p>As you talk to Zynkbot, it remembers what you tell it about yourself. What it learns about you is kept on this device. There is no account to create, and no company holds a profile of you.</p>
          </div>

          <div className="feature-item">
            <strong>You are in control of what it knows.</strong>
            <p>A page called the Memory Manager lists every memory. You can alter a memory, delete one, or add your own. When a new fact contradicts an old one, Zynkbot asks you which is right. Under a reply, the line View recalled memories shows which memories were used for it.</p>
          </div>

          <div className="feature-item">
            <strong>You choose the model.</strong>
            <p>The model you select is the AI that answers your messages. With Sophro, the model on this device, your messages go to no AI company. A cloud model such as Claude or ChatGPT is stronger on hard questions. It needs your own API key, and what you ask it goes to the company that runs it, together with up to 30 of your memories, the ones the search finds closest to your question.</p>
          </div>

          <div className="feature-item">
            <strong>One memory on all your devices.</strong>
            <p>ZynkSync gives all your devices the same set of memories. They talk to each other directly, over your own Wi-Fi, with no cloud in between. ZynkLink passes files between your Zynkbot and another person's, and ZChat is a private chat between two devices.</p>
          </div>

          <div className="feature-item">
            <strong>Kits and snap-ins.</strong>
            <p>A kit gives the memory a job: a grocery list, a kitchen, a to-do list. Snap-ins are bigger add-ons, such as Diet. Some of them are paid. Zynkbot itself will always be free.</p>
          </div>

          <div className="feature-item">
            <strong>Your documents and the web.</strong>
            <p>The Knowledge Base lets Zynkbot answer from your own documents. When a question needs current information, Zynkbot says so and offers a web search.</p>
          </div>

          <div className="feature-item">
            <strong>Safety is your setting.</strong>
            <p>A setting called Containment Mode decides what Zynkbot will and will not answer. You set it, not a company. There are five modes, from one that filters nothing to one meant for children.</p>
          </div>

          <div className="feature-item">
            <strong>Ensemble.</strong>
            <p>Ensemble asks several AI models the same question at once and gives you one answer that says where they agree and where they differ.</p>
          </div>
        </div>

        <div className="about-section">
          <h3>Technical Architecture</h3>

          <p className="tech-description">
            Zynkbot uses vector embeddings for semantic memory search and
            supports both local inference and API backends.
          </p>

          <p className="tech-description">
            <strong>Conversational Memory and RAG:</strong> Most AI assistants use RAG
            (Retrieval-Augmented Generation) to look things up in a fixed set of documents.
            Zynkbot is built around conversational memory for a personal AI: it learns from your
            interactions, preferences, and life context, and you can read, edit and delete
            everything it keeps. It has document retrieval too: add files to the Knowledge Base,
            turn on KB, and Zynkbot answers from them alongside your memories.
          </p>

          <div className="performance-note">
            <strong>Note on Local Model Performance:</strong>
            <p>Local models work today on desktop computers and on Android phones. On a desktop the model runs on the processor (CPU) by default, which works on any computer. When Zynkbot is built with CUDA enabled on a computer with an NVIDIA graphics card, the model runs on the card instead, which is much faster. On Android the model runs on the phone itself. A local model is slower than a cloud model, and how much slower depends on your hardware.</p>
          </div>
        </div>

        <div className="about-links">
          <a
            href="https://github.com/MSkill1/zynkbot"
            onClick={(e) => openInBrowser(e, "https://github.com/MSkill1/zynkbot")}
            className="about-link"
          >
            View on GitHub
          </a>
          <a
            href="https://github.com/MSkill1/zynkbot/tree/main/docs"
            onClick={(e) => openInBrowser(e, "https://github.com/MSkill1/zynkbot/tree/main/docs")}
            className="about-link"
          >
            Documentation
          </a>
        </div>

        <div className="about-footer">
          <p>The AI that works for you — not the other way around.</p>
        </div>
    </ControlsPage>
  );
}
