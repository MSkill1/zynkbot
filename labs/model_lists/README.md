# The lists of cloud models, kept up to date from the website

The companies behind the cloud models add and retire models every few weeks. The lists in
the API Keys window, the default of each company and the prices behind the cost page are
fixed in each build of Zynkbot. Since 31 December 2026 the website's answer to the
once-a-day version check can carry newer lists, so a copy in use stays current between
releases. What the app does with them, and what it never does, is written at the top of
`zynkbot_rust/src-tauri/src/cloud_models.rs`.

## What is here

- `make_block.py` makes the block from the lists in the code. It reads the names, the
  words beside them and the defaults from `zynkbot_rust/src/components/APIKeyModal.jsx`,
  and the prices from `zynkbot_rust/src-tauri/src/usage_log.rs`. It reads nothing from
  the network.
- `models_block.json` is its last output. A test in `cloud_models.rs` reads it: the block
  must pass the rules the app holds the site's block to, and must name the same models
  and defaults as the page.

## The monthly steps

1. Look at each company's own list of models and its price page.
2. Bring the lists in `APIKeyModal.jsx` and the prices in `usage_log.rs` up to what was
   found, the way it has been done before: a new model is tried with a real call, and a
   newcomer is measured on the question set (`labs/reply_bench`) before it becomes a
   default.
3. Set `BUILT_IN_CHECKED` in `cloud_models.rs` and `PRICES_CHECKED` in `usage_log.rs` to
   the day of the look.
4. Run `python3 make_block.py <a day after BUILT_IN_CHECKED>`, then the tests.
5. Put the block into the website's `zynkbot/latest.json` (`--into`) and publish the site.

A copy takes the site's block only when its day is later than the day of the lists built
into that copy. The block published in step 5 therefore carries a later day than the
build that was just made from the same lists, and a copy of that build goes on using its
own lists, which are the same. Older copies take the block.

`min_app` (`--min-app 1.1.0`) keeps a block away from copies older than that version. Use
it when a new name needs code that older copies do not have.

Taking the block off the site puts every copy back on its built-in lists at its next
check.
