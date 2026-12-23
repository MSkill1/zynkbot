import React from 'react';
import fs from 'fs';
import path from 'path';
import { render, screen } from '@testing-library/react';
import ControlsPage from './ControlsPage';

// The head of a page on a phone held upright (KI-251, a tester's report, 2026-12-23; Matt:
// "fix the header"): beside the Tour button the sentence that describes the page broke into
// three or four lines, and the page began lower. A narrow screen leaves that sentence out.
describe('the line under a page title', () => {
  it('is for wide screens only when it describes the page and a Tour button stands beside it', () => {
    render(<ControlsPage title="ZynkSync" tour="sync" describes subtitle="Link your own devices">x</ControlsPage>);
    expect(screen.getByText('Link your own devices').className).toBe('wide-only');
    expect(screen.getByRole('button', { name: /Tour/ })).toBeTruthy();
  });

  it('always shows when it tells something, such as a count', () => {
    render(<ControlsPage title="Grocery list" tour="grocery" subtitle="3 to get">x</ControlsPage>);
    expect(screen.getByText('3 to get').className).toBe('');
  });

  it('always shows when no Tour button stands beside it', () => {
    render(<ControlsPage title="Getting Started" describes subtitle="Einstein demo, guided setup">x</ControlsPage>);
    expect(screen.getByText('Einstein demo, guided setup').className).toBe('');
    expect(screen.queryByRole('button', { name: /Tour/ })).toBeNull();
  });

  it('is left out by the style sheet on a narrow screen and nowhere else', () => {
    const css = fs.readFileSync(path.join(__dirname, '../styles/ControlsPage.css'), 'utf8');
    const rule = '.controls-page-title small.wide-only { display: none; }';
    expect(css.split(rule).length).toBe(2);
    const narrow = css.slice(css.indexOf('@media (max-width: 520px)'));
    expect(narrow).toContain(rule);
  });
});
