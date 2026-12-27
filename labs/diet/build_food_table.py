#!/usr/bin/env python3
"""Build the food table the Diet snap-in looks foods up in, from USDA FoodData Central's
SR Legacy release (public domain, https://fdc.nal.usda.gov/download-datasets).

    python3 -I build_food_table.py <folder with the unzipped SR Legacy CSVs> <out.tsv>

One line per food, tab separated:
    fdc_id  category  description  kcal  protein  fat  carbs  fiber  portions
The numbers are per 100 g. `portions` is `amount|what|grams` joined with `;`
("1|large|50;1|cup (4.86 large eggs)|243"). A food with no energy value is left out.
"""
import csv, sys, os

src, out = sys.argv[1], sys.argv[2]
WANT = {"1008": "kcal", "1003": "protein", "1004": "fat", "1005": "carbs", "1079": "fiber"}

def rows(name):
    with open(os.path.join(src, name), newline="", encoding="utf-8") as f:
        yield from csv.DictReader(f)

foods = {r["fdc_id"]: {"desc": r["description"].strip(), "cat": r["food_category_id"]} for r in rows("food.csv")}
for r in rows("food_nutrient.csv"):
    k = WANT.get(r["nutrient_id"])
    if k and r["fdc_id"] in foods and r["amount"] != "":
        foods[r["fdc_id"]][k] = float(r["amount"])
portions = {}
for r in rows("food_portion.csv"):
    try: amount, grams = float(r["amount"] or 1), float(r["gram_weight"])
    except ValueError: continue
    what = " ".join((r["modifier"] or r["portion_description"] or "serving").split())
    if grams > 0: portions.setdefault(r["fdc_id"], []).append((int(r["seq_num"] or 0), amount, what, grams))

num = lambda v: ("%.2f" % v).rstrip("0").rstrip(".")
kept = 0
with open(out, "w", encoding="utf-8") as f:
    for fid in sorted(foods, key=int):
        d = foods[fid]
        if "kcal" not in d: continue
        ps = ";".join("%s|%s|%s" % (num(a), w.replace("|", "/").replace(";", ","), num(g)) for _, a, w, g in sorted(portions.get(fid, [])))
        f.write("\t".join([fid, d["cat"], d["desc"].replace("\t", " ")] + [num(d.get(k, 0.0)) for k in ("kcal", "protein", "fat", "carbs", "fiber")] + [ps]) + "\n")
        kept += 1
print(kept, "foods written to", out)
