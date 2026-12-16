import React, { useState } from 'react';
import Icon, { hasIcon } from './Icon';
import '../styles/ControlsPage.css';

/**
 * The planned snap-ins on the Snap-ins page (ui-redo, 2026-10-25), under the ones that
 * exist (Diet, since 2026-12-06, listed by KitsPanel kind="snapin"). Since 2026-12-11 in
 * two groups, personal and professional (Matt), each plan with a description that opens
 * on tap: what it would look like and why it helps. Nothing here is built; the wording
 * says so. The one exception is the Therapist row, which opens the early demo of a therapist
 * journal (SnapInModal), labeled as a demo. The full list these were chosen from is in docs/snap_ins.
 */
const PLANS = [
  {
    key: 'loops', group: 'personal', icon: '⏳', name: 'Procrastination Loop Breaker', color: '#ffb86c',
    what: 'Finds the things you keep saying you will do and have not done, from your own notes and conversations. It shows them without judgment and helps you see what is in the way.',
    why: 'It can only work from a long memory of what you have said. That is what Zynkbot keeps, and it stays on your device.',
  },
  {
    key: 'lookback', group: 'personal', icon: '🪞', name: 'Looking Back', color: '#8be9fd',
    what: 'Reads your own memories and conversations over a time you choose and says what it sees: how your views, your habits and your life have changed, subjects that keep returning, goals you keep naming, and where what you do has drifted from what you said you wanted.',
    why: 'Only an assistant that holds your history can do this, and here that history is kept on your own device. It runs when you ask, not in the background.',
  },
  {
    key: 'caregiver', group: 'personal', icon: '🩺', name: 'Caregiver', color: '#50fa7b',
    what: 'For someone you look after: their medicines and times, allergies, appointments, and what the doctor said. Ask what changed since the last visit, or what to tell the next person helping.',
    why: 'Another person\'s health details stay on your own device. It records and reminds; it does not give medical advice.',
  },
  {
    key: 'parenting', group: 'personal', icon: '🧸', name: 'Parenting Companion', color: '#bd93f9',
    what: 'For the long run of raising a child: what you agreed with them, what you said last time, what worked and what did not. Before a hard talk, ask what you promised, or have Zynkbot read your message back for tone.',
    why: 'Children notice when the rules change from week to week. A memory that is only yours helps you stay consistent, and what it holds about your family is kept on your own devices.',
  },
  {
    key: 'recovery', group: 'personal', icon: '🌅', name: 'Recovery Companion', color: '#f1fa8c',
    what: 'For someone leaving a habit behind: a daily check-in in your own words, the days counted, what set off a hard moment and what got you through it. On a difficult day, ask what has helped before.',
    why: 'These are the notes people least want on a company\'s servers, so they stay on your device. It keeps your record and reminds you of your own words; it is not treatment and does not replace a sponsor, a counselor or a doctor.',
  },
  {
    key: 'therapist', group: 'professional', icon: '🧠', name: 'Therapist', color: '#ff79c6', demo: true,
    what: 'A workspace per client: dated session notes, kept and indexed on this device. Between sessions, ask what came up last time, which themes keep returning, what the homework was.',
    why: 'Clinical notes are the most sensitive text a person writes. With a model on the device the notes go to no company, and HIPAA containment mode keeps chat history off.',
  },
  {
    key: 'legal', group: 'professional', icon: '⚖️', name: 'Legal', color: '#bd93f9',
    what: 'A workspace per matter: its documents in the knowledge base, a timeline, deadlines, and your own precedents to draft from. Ask across a matter in plain words: what the lease says about renewal, when notice was served.',
    why: 'Privileged material stays on your own machine instead of a vendor\'s servers, and answers point at your documents, not the open internet.',
  },
  {
    key: 'journalist', group: 'professional', icon: '📰', name: 'Journalist', color: '#8be9fd',
    what: 'Sources, interview notes and documents organized by story, with a timeline to check claims against. Ask what a source said in March, or which documents mention a name.',
    why: 'A reporter\'s notes protect the people in them. Kept on your device, no third-party account holds them. In a hostile environment or country, an AI assistant that runs on your own device and keeps no account anywhere may be the only one you can use.',
  },
  {
    key: 'fieldwork', group: 'professional', icon: '🔧', name: 'Field Work', color: '#f1fa8c',
    what: 'A record per job site and per piece of equipment: what was done, what was flagged, what the client said. Before a visit, ask what happened last time at this address, or when this unit was last serviced.',
    why: 'It works with no signal, in a basement or on a roof, and your clients\' details stay on your own phone.',
  },
  {
    key: 'clients', group: 'professional', icon: '📇', name: 'Client Log', color: '#ffb86c',
    what: 'A page per client or student: goals, history, what you covered last time, what they prefer. For trainers, music teachers, tutors and freelancers. Before a session, ask where you left off.',
    why: 'Your clients\' details stay with you, not in another company\'s account, and nothing is lost between sessions.',
  },
  {
    key: 'research', group: 'professional', icon: '🔬', name: 'Research Log', color: '#50fa7b',
    what: 'Hypotheses, experiment notes and sources for one long project, kept in order. Ask what you concluded in March, which sources disagree, or what is still open.',
    why: 'Unpublished work stays on your own machine, and the memory keeps the thread across months.',
  },
];
/** `group` is "personal" or "professional": the page has a heading for each (App.jsx). */
export default function SnapInPlans({ group = 'professional', onTrySample }) {
  const [open, setOpen] = useState(null);
  const professional = group === 'professional';
  return (
    <div>
      <p style={{ fontSize: '0.9rem', color: '#e6e6e6', lineHeight: 1.6, margin: '0 0 14px' }}>
        {professional
          ? <>Planned, after version 1.0: each one is a workspace built on Zynkbot's memory and knowledge base. Tap one to see what it will do.</>
          : <>Planned, after version 1.0. Tap one to see what it will do.</>}
      </p>
      {PLANS.filter(p => p.group === group).map(p => {
        const isOpen = open === p.key;
        return (
          <div key={p.key} className="controls-menu-btn controls-menu-row" style={{ borderColor: p.color, flexDirection: 'column', alignItems: 'stretch', cursor: 'pointer' }} onClick={() => setOpen(isOpen ? null : p.key)}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
              <span className="controls-menu-icon">{hasIcon(p.icon) ? <Icon name={p.icon} size={20} /> : p.icon}</span>
              <span className="controls-menu-text">
                <b>{p.name}</b>
                <small>{p.demo && onTrySample ? 'Planned · a working demo is inside' : 'Planned'}</small>
              </span>
              <span className="controls-menu-chevron">{isOpen ? '▾' : '›'}</span>
            </div>
            {isOpen && (
              <div style={{ marginTop: '10px', paddingTop: '10px', borderTop: '1px solid #44475a', fontSize: '0.88rem', lineHeight: 1.55, color: '#e6e6e6' }}>
                <p style={{ margin: '0 0 8px' }}><b style={{ color: p.color }}>What it looks like.</b> {p.what}</p>
                <p style={{ margin: 0 }}><b style={{ color: p.color }}>Why it helps.</b> {p.why}</p>
                {/* The therapist journal that was built first, as a demo of the idea (Matt,
                    2026-12-12: it "should still be there, just labeled as a demo"). It was a
                    button at the foot of the page, where he did not find it. */}
                {p.demo && onTrySample && (
                  <button onClick={(e) => { e.stopPropagation(); onTrySample(); }}
                    style={{ width: '100%', marginTop: '12px', padding: '10px', background: 'none', border: `1px solid ${p.color}`, borderRadius: '8px', color: p.color, cursor: 'pointer', fontSize: '0.9rem', fontWeight: 'bold' }}>
                    Demo: try the therapist journal
                  </button>
                )}
              </div>
            )}
          </div>
        );
      })}
      {professional && (
        <p style={{ fontSize: '0.85rem', color: '#9aa5c4', lineHeight: 1.55, margin: '14px 0 8px' }}>
          Anyone can build a snap-in for Zynkbot, to give away or to sell.
        </p>
      )}
    </div>
  );
}
