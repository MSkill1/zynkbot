import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';

// Under a reply that reads like a recipe, while the Kitchen kit is on (Matt, 2026-12-19:
// after Meal prep printed a recipe there was "no way to name it or save it or anything",
// and nothing led to the Kitchen's questions about a cooked dish).
//   Save recipe: the app keeps this reply word for word under Recipes, and the line under
//     the buttons says what it was saved as. Since 2026-12-20 it is the one way to keep a
//     reply as a recipe (the sentence "save that as a recipe" did the same until then).
//   I made it: the dish goes under Meals you made and the Kitchen window opens, where it
//     asks what is left of what the dish used, how many portions went in the freezer, and
//     "Save this to your recipes?" (2026-12-20; "how it went" until then). The recipe is kept
//     as well, if it is not yet (Matt, the same day, after
//     trying it: the dish stood under Meals you made with nothing to cook it from again, "It
//     didn't go into recipes or anything"). The dish there then has its Recipe link. A reply
//     whose dish the app could not name is not kept this way: its name would not be the
//     dish's, and Save recipe is beside it.
// Whether a reply is a recipe, and what its dish is called, the app decides (recipes.rs);
// nothing here is told to a model.
//
// Props: text (the reply), asked (the person's message before it), userId,
// onMadeIt(dish or null): the page enters the dish and opens the Kitchen.
const seen = new Map(); // reply text → what the app said of it, so a re-drawn thread does not ask again

const btn = { background: 'transparent', border: '1px solid #50fa7b', color: '#50fa7b', borderRadius: '8px', padding: '8px 14px', fontSize: '0.9rem', fontWeight: 'bold', cursor: 'pointer', minHeight: '40px' };

export default function RecipeButtons({ text, asked, userId, onMadeIt }) {
  const [recipe, setRecipe] = useState(() => seen.get(text) ?? null);
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    if (seen.has(text)) { setRecipe(seen.get(text)); return undefined; }
    let gone = false;
    invoke('kitchen_reply_recipe', { text, asked: asked || null })
      .then((r) => { seen.set(text, r || null); if (seen.size > 400) seen.delete(seen.keys().next().value); if (!gone) setRecipe(r || null); })
      .catch(() => { if (!gone) setRecipe(null); });
    return () => { gone = true; };
  }, [text, asked]);

  if (!recipe) return null;

  const save = async () => {
    setBusy(true);
    try {
      const said = await invoke('kitchen_reply_save', { userId, text, asked: asked || null });
      setNote(said);
      setSaved(/^(Saved as a recipe|That recipe is already saved)/.test(said || ''));
    } catch (e) { setNote(`Not saved: ${e}`); }
    setBusy(false);
  };
  // The dish is entered whether or not the recipe could be kept: what failed is said in the line below.
  const madeIt = async () => {
    if (recipe.dish && !saved && !busy) await save();
    onMadeIt?.(recipe.dish || null);
  };

  return (
    <div style={{ marginTop: '10px' }}>
      <div style={{ display: 'flex', gap: '10px', flexWrap: 'wrap' }}>
        <button type="button" style={{ ...btn, opacity: busy || saved ? 0.6 : 1 }} disabled={busy || saved} onClick={save}
          title="Keep this recipe word for word in your Kitchen, under Recipes">
          {saved ? '✓ Recipe saved' : 'Save recipe'}
        </button>
        <button type="button" style={btn} onClick={madeIt}
          title="Put this dish under Meals you made and keep its recipe; the Kitchen then asks whether to keep it">
          I made it
        </button>
      </div>
      {note && <div role="status" style={{ marginTop: '6px', color: '#9aa5c4', fontSize: '0.85rem' }}>{note}</div>}
    </div>
  );
}

// For the tests: what the app said of replies is kept between drawings.
export const forgetSeenReplies = () => seen.clear();
