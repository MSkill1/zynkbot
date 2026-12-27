import React from 'react';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';
import { chatIntroButtons } from './PageIntro';

// The buttons for the gallery and the camera are shown on a phone only (App.jsx:
// window.AndroidPaths.pickImages, window.AndroidCamera). On 2026-12-16 a first start on a
// computer told the newcomer about both.
test('a computer is told of the buttons it has, and not of the gallery and camera buttons', () => {
  render(<p data-testid="notice">{chatIntroButtons(false)}</p>);
  expect(screen.getByTestId('notice')).toHaveTextContent(
    'Under the box: KB searches your documents, and the paper clip attaches a file or a picture.'
  );
  expect(screen.getByTestId('notice')).not.toHaveTextContent(/gallery|camera/);
});

test('a phone is told of all four buttons', () => {
  render(<p data-testid="notice">{chatIntroButtons(true)}</p>);
  expect(screen.getByTestId('notice')).toHaveTextContent(
    'Under the box: KB searches your documents, the paper clip attaches a file, the picture button attaches a photo from your gallery, and the camera takes one.'
  );
});
