# Diet snap-in: the food table

`build_food_table.py` turns USDA FoodData Central's **SR Legacy** release into the table the
app carries (`zynkbot_rust/src-tauri/kits/foods_usda.tsv`, 7,793 foods, per 100 g: energy,
protein, fat, carbohydrate, fiber, and USDA's household portions).

    python3 -I build_food_table.py <folder with the unzipped SR Legacy CSVs> ../../zynkbot_rust/src-tauri/kits/foods_usda.tsv

The CSVs are the "SR Legacy" download (April 2018) from https://fdc.nal.usda.gov/download-datasets.
They are not kept in this repository. USDA food composition data is in the public domain; the
suggested citation is: U.S. Department of Agriculture, Agricultural Research Service.
FoodData Central, 2019. fdc.nal.usda.gov.

`zynkbot_rust/src-tauri/kits/food_aliases.tsv` is hand-made: the name a person says, the row
of the table it means, and what one of it weighs (`50 g, 1 large`). A portion that is a
measure can say how many pieces it holds (`28 g, 1 oz (about 23 almonds)`), so that "10
almonds" is counted by the piece. `diet.rs` reads both files; its tests check that every
name points at a row.

To see what a list of lines comes out as (one "amount food" per line):

    DIET_TRY=/path/lines.txt LD_LIBRARY_PATH=lib/vosk cargo test --features cuda --lib diet::tests::try_lines -- --ignored --nocapture
