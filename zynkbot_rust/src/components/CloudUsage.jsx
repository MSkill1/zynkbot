import React, { useEffect, useState } from "react";
import { invoke } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';

// What the cloud models have cost on this device (2026-12-09; Matt: "could you install
// some way to monitor some cost and your spending"). The counts come from usage_log.rs,
// which adds up what every provider reports for each call; the dollar figures are worked
// out there from a dated price list. Shown at the top of the cost page, with no button of
// its own.

const PROVIDERS = {
  anthropic: { name: "Claude", bill: "https://console.anthropic.com/settings/billing" },
  openai: { name: "GPT", bill: "https://platform.openai.com/settings/organization/billing/overview" },
  xai: { name: "Grok", bill: "https://console.x.ai/" },
  mistral: { name: "Mistral", bill: "https://console.mistral.ai/billing" },
};

// 950 -> "950", 61,300 -> "61k", 1,940,000 -> "1.9M"
export function shortCount(n) {
  if (n < 1000) return String(n);
  if (n < 999500) return `${Math.round(n / 1000)}k`;
  return `${(n / 1e6).toFixed(1).replace(/\.0$/, '')}M`;
}

// A period's figure in words: "about $3.12", "at least $3.12" when part of it has no
// price here, "under 1 cent", or "nothing counted".
export function money(period) {
  if (!period || period.rows.length === 0) return "nothing counted";
  const amount = period.usd < 0.005 ? "under 1 cent" : `$${period.usd.toFixed(2)}`;
  if (period.partial) return period.usd < 0.005 ? "tokens only, no price here" : `at least ${amount}`;
  return period.usd < 0.005 ? amount : `about ${amount}`;
}

function rowMoney(row) {
  if (row.usd == null) return "no price here";
  return row.usd < 0.005 ? "under 1¢" : `$${row.usd.toFixed(2)}`;
}

function longDate(day) {
  const [y, m, d] = day.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, { day: 'numeric', month: 'long', year: 'numeric' });
}

function monthName(key) {
  const [y, m] = key.split('-').map(Number);
  return new Date(y, m - 1, 1).toLocaleDateString(undefined, { month: 'long' });
}

const cell = { padding: '7px 10px', color: '#ececec', verticalAlign: 'top' };
const head = { padding: '7px 10px', textAlign: 'left', color: '#f8f8f2', fontWeight: 'normal' };

export default function CloudUsage() {
  const [report, setReport] = useState(null);

  useEffect(() => {
    let live = true;
    invoke('get_cloud_usage').then(r => { if (live) setReport(r); }).catch(() => {});
    return () => { live = false; };
  }, []);

  if (!report) return null;

  const title = <h3 style={{ color: '#8be9fd', marginBottom: '10px' }}>What you have used</h3>;
  if (!report.since) {
    return (
      <div style={{ marginBottom: '24px' }} data-testid="cloud-usage">
        {title}
        <p style={{ color: '#ececec', lineHeight: 1.6 }}>
          Nothing counted yet. From now on this device counts what each cloud model is sent and what it sends back, and shows here what that comes to.
        </p>
      </div>
    );
  }

  const shown = report.this_month.rows.length > 0 ? report.this_month : report.last_month;
  // Last month is a line of its own only when this device was already counting then: on a
  // device that began this month it could only ever read "nothing counted".
  const lines = [["Today", report.today], [`${monthName(report.this_month.key)} so far`, report.this_month]];
  if (report.since < `${report.this_month.key}-01`) lines.push([monthName(report.last_month.key), report.last_month]);
  const providers = [...new Set(shown.rows.map(r => r.provider))].filter(p => PROVIDERS[p]);
  const fromProvider = shown.rows.some(r => r.usd_from_provider);

  return (
    <div style={{ marginBottom: '24px' }} data-testid="cloud-usage">
      {title}
      <p style={{ color: '#ececec', lineHeight: 1.6, marginBottom: '10px' }}>
        On this device, counted since {longDate(report.since)}.
      </p>

      <table style={{ borderCollapse: 'collapse', marginBottom: '14px', fontSize: '0.95rem' }}>
        <tbody>
          {lines.map(([label, period]) => (
            <tr key={label}>
              <td style={{ padding: '3px 18px 3px 0', color: '#ececec' }}>{label}</td>
              <td style={{ padding: '3px 0', color: '#50fa7b', fontWeight: 'bold' }}>{money(period)}</td>
            </tr>
          ))}
        </tbody>
      </table>

      {shown.rows.length > 0 && (
        <table style={{ width: '100%', borderCollapse: 'collapse', marginBottom: '12px', fontSize: '0.85rem' }}>
          <thead>
            <tr style={{ background: '#44475a' }}>
              <th style={head}>{monthName(shown.key)}, by model</th>
              <th style={head}>Calls</th>
              <th style={head}>Tokens in</th>
              <th style={head}>Tokens out</th>
              <th style={{ ...head, color: '#50fa7b' }}>Cost</th>
            </tr>
          </thead>
          <tbody>
            {shown.rows.map((row, i) => {
              const sent = row.input_tokens + row.cache_write_tokens + row.cache_read_tokens;
              return (
                <tr key={`${row.provider} ${row.model}`} style={{ background: i % 2 === 0 ? '#21222c' : '#282a36' }}>
                  <td style={cell}>
                    {(PROVIDERS[row.provider] || { name: row.provider }).name} <span style={{ color: '#a9b1d6' }}>{row.model}</span>
                    {row.searches > 0 && (
                      <div style={{ color: '#a9b1d6', fontSize: '0.8rem' }}>
                        {row.searches === 1 ? "1 web search" : `${row.searches} web searches`}{row.searches_not_in_usd ? ", billed on top" : ""}
                      </div>
                    )}
                  </td>
                  <td style={cell}>{row.calls}</td>
                  <td style={cell}>
                    {shortCount(sent)}
                    {row.cache_read_tokens > 0 && (
                      <div style={{ color: '#a9b1d6', fontSize: '0.8rem' }}>{shortCount(row.cache_read_tokens)} at the cache price</div>
                    )}
                  </td>
                  <td style={cell}>{shortCount(row.output_tokens)}</td>
                  <td style={{ ...cell, color: '#50fa7b', fontWeight: 'bold' }}>{rowMoney(row)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}

      <p style={{ color: '#a9b1d6', fontSize: '0.8rem', lineHeight: 1.5, marginBottom: '6px' }}>
        The figures are worked out from the token counts each provider reports, at list prices checked on {longDate(report.prices_checked)}{fromProvider ? "; Grok's are xAI's own" : ""}.
        {' '}A model with no price here is counted in tokens only. Dictation sent to OpenAI is not counted. The bill itself is on the provider's own page:
        {providers.map(p => (
          <React.Fragment key={p}>
            {' '}
            <button
              onClick={() => openUrl(PROVIDERS[p].bill)}
              style={{ background: 'none', border: 'none', padding: 0, color: '#8be9fd', textDecoration: 'underline', cursor: 'pointer', fontSize: '0.8rem' }}
            >{PROVIDERS[p].name}</button>
          </React.Fragment>
        ))}
      </p>
    </div>
  );
}
