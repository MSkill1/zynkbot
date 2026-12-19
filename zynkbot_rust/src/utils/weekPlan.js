// The week of dinners is set aside for 1.0 (Matt, 2026-12-18). What he had asked for was
// meal prep, one dish cooked in a large batch and frozen, and that is what the Kitchen
// offers now (utils/mealPrep.js, src-tauri/src/prep.rs). Of the week he said that planning
// every dinner is not practical for most kitchens, and that two planning features are
// confusing at a first launch. He asked for the code to be kept: the This week section of
// KitchenModal.jsx is all there, and so is the app's side (src-tauri/src/meals.rs).
// docs/ROADMAP.md lists it for after 1.0.
//
// To bring it back: true here, and WEEK_PLAN_IN_APP in src-tauri/src/meals.rs.
let on = false;

/** Is the week of dinners shown? */
export const weekPlanOn = () => on;

/** For the tests of the code that is kept (KitchenModal.test.jsx). */
export const setWeekPlanForTests = (value) => { on = !!value; };
