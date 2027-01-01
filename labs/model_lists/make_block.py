#!/usr/bin/env python3
"""Makes the `models` block of the website's latest.json from the lists in the code.

The lists of cloud models have one source: the API Keys window
(zynkbot_rust/src/components/APIKeyModal.jsx) for the names, the words beside them and
the defaults, and the cost page's list (zynkbot_rust/src-tauri/src/usage_log.rs) for the
prices. This tool reads both and writes the block the app reads from the site
(zynkbot_rust/src-tauri/src/cloud_models.rs says what the app does with it).

    python3 make_block.py 2027-01-01                 writes models_block.json beside this file
    python3 make_block.py 2027-01-01 --min-app 1.0.0 a block older copies leave alone
    python3 make_block.py 2027-01-01 --into /path/to/site/zynkbot/latest.json
                                                     also puts the block into that file

The day is the day the lists were checked against each company's own. It reads nothing
from the network and sends nothing. See README.md for the monthly steps.
"""
import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent
APP = HERE.parent.parent / "zynkbot_rust"
PAGE = APP / "src" / "components" / "APIKeyModal.jsx"
PRICES = APP / "src-tauri" / "src" / "usage_log.rs"
PROVIDER_OF_KEY = {"ANTHROPIC_API_KEY": "anthropic", "OPENAI_API_KEY": "openai", "XAI_API_KEY": "xai", "MISTRAL_API_KEY": "mistral"}


def lists_of_the_page():
    """Each provider's models and default, in the order of the page."""
    found, provider = {}, None
    for line in PAGE.read_text(encoding="utf-8").splitlines():
        t = line.strip()
        key = re.match(r'key: "([A-Z_]+)"', t)
        if key:
            provider = PROVIDER_OF_KEY.get(key.group(1))
            if provider:
                found[provider] = {"default": None, "models": []}
        if not provider:
            continue
        model = re.match(r'\{ id: "([^"]+)", label: "([^"]+)" \}', t)
        if model:
            found[provider]["models"].append({"id": model.group(1), "label": model.group(2)})
        default = re.match(r'defaultModel: "([^"]+)"', t)
        if default:
            found[provider]["default"] = default.group(1)
            provider = None
    return found


def prices_of_the_core():
    """(provider, name) -> [input, cache write, cache read, output], dollars per million tokens."""
    line = re.compile(r'\("([a-z]+)", "([^"]+)", ([0-9.]+), ([0-9.]+), ([0-9.]+), ([0-9.]+)\),')
    return {(m.group(1), m.group(2)): [float(m.group(i)) for i in (3, 4, 5, 6)] for m in line.finditer(PRICES.read_text(encoding="utf-8"))}


def price_of(prices, provider, model):
    """The model's own price, or that of the plain name it is a dated form of; the longest name wins."""
    best = None
    for (p, name), price in prices.items():
        if p != provider or not model.startswith(name):
            continue
        rest = model[len(name):]
        if rest == "" or re.match(r"-\d{4}", rest):
            if best is None or len(name) > len(best[0]):
                best = (name, price)
    return best[1] if best else None


def main(argv):
    if len(argv) < 2 or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", argv[1]):
        sys.exit(__doc__)
    block = {"checked": argv[1]}
    if "--min-app" in argv:
        block["min_app"] = argv[argv.index("--min-app") + 1]
    lists, prices = lists_of_the_page(), prices_of_the_core()
    if sorted(lists) != sorted(PROVIDER_OF_KEY.values()):
        sys.exit(f"expected the four providers on the page, found {sorted(lists)}")
    for provider, found in lists.items():
        if not found["models"] or found["default"] not in [m["id"] for m in found["models"]]:
            sys.exit(f"{provider}: no models, or a default that is not on its list")
        for m in found["models"]:
            price = price_of(prices, provider, m["id"])
            if price:
                m["price"] = price
        block[provider] = found
    out = HERE / "models_block.json"
    out.write_text(json.dumps(block, indent=2) + "\n", encoding="utf-8")
    priced = sum(1 for p in PROVIDER_OF_KEY.values() for m in block[p]["models"] if "price" in m)
    total = sum(len(block[p]["models"]) for p in PROVIDER_OF_KEY.values())
    print(f"{out.name}: {total} models of 4 providers, {priced} with a price, checked {argv[1]}")
    if "--into" in argv:
        site = pathlib.Path(argv[argv.index("--into") + 1])
        latest = json.loads(site.read_text(encoding="utf-8"))
        latest["models"] = block
        site.write_text(json.dumps(latest, indent=2) + "\n", encoding="utf-8")
        print(f"put into {site}")


if __name__ == "__main__":
    main(sys.argv)
