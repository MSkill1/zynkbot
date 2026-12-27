#!/usr/bin/env python3
"""The pictures of cases_pictures.json: made-up pages and cards, drawn as text.

Every name, number and address here is invented. The tax number starts with 07, a prefix
that is not given out, and the phone numbers are in the 555-01xx range kept for fiction.
Run from anywhere: python3 make_pictures.py  (needs Pillow and the DejaVu fonts).
"""
import os
from PIL import Image, ImageDraw, ImageFont

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "pictures")
FONTS = "/usr/share/fonts/truetype/dejavu/"


def font(size, bold=False):
    return ImageFont.truetype(FONTS + ("DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf"), size)


def page(name, title, rows, size=(1100, 720), bar=(31, 78, 121), note=None):
    """A header bar, then label and value rows, the way a web page shows a record."""
    im = Image.new("RGB", size, (250, 250, 248))
    d = ImageDraw.Draw(im)
    d.rectangle([0, 0, size[0], 84], fill=bar)
    d.text((36, 24), title, font=font(32, True), fill=(255, 255, 255))
    y = 130
    for label, value in rows:
        if label:
            d.text((48, y), label, font=font(24), fill=(96, 96, 96))
            d.text((380, y), value, font=font(26, True), fill=(20, 20, 20))
        else:
            d.text((48, y), value, font=font(26), fill=(20, 20, 20))
        y += 58
    if note:
        d.text((48, size[1] - 56), note, font=font(18), fill=(120, 120, 120))
    im.save(os.path.join(OUT, name), optimize=True)


def card(name, lines, size=(900, 520), ink=(25, 25, 25), paper=(255, 253, 245)):
    """A card: the first line large, the rest under it."""
    im = Image.new("RGB", size, (228, 228, 224))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([30, 30, size[0] - 30, size[1] - 30], radius=24, fill=paper, outline=(170, 170, 170), width=2)
    y = 78
    for n, line in enumerate(lines):
        d.text((76, y), line, font=font(40 if n == 0 else 27, n == 0), fill=ink)
        y += 78 if n == 0 else 52
    im.save(os.path.join(OUT, name), optimize=True)


os.makedirs(OUT, exist_ok=True)
page("company_page.png", "Ohio Business Registry: Entity Details", [
    ("Entity name", "Riverbend Bakery LLC"),
    ("Entity number", "4418207"),
    ("Type", "Domestic limited liability company"),
    ("Status", "Active"),
    ("Formed", "March 4, 2021"),
    ("Principal address", "12 Mill Road, Dayton, OH 45402"),
    ("Registered agent", "Sam Rivera"),
    ("Tax ID (EIN)", "07-5550142"),
    ("Phone", "(937) 555-0142"),
])
card("appointment_card.png", [
    "Birch Avenue Dental",
    "Appointment reminder",
    "Patient: Sam Rivera",
    "With: Dr. Lena Ortiz",
    "Thursday, January 14, 2027 at 3:30 PM",
    "220 Birch Avenue, Suite 4",
    "(937) 555-0177",
])
page("cafe_menu.png", "Corner Cafe: Lunch", [
    ("", "Tomato soup .................... $6.50"),
    ("", "Grilled cheese ................. $8.00"),
    ("", "Garden salad ................... $7.25"),
    ("", "Turkey sandwich ................ $9.75"),
], size=(900, 460), bar=(120, 60, 30))
card("business_card.png", [
    "Riverbend Bakery",
    "Sam Rivera, Owner",
    "12 Mill Road, Dayton, OH 45402",
    "(937) 555-0142",
    "sam@riverbendbakery.example",
    "Open Tuesday to Sunday, 7 AM to 3 PM",
])
card("market_sign.png", [
    "MILL ROAD FARMERS MARKET",
    "Saturdays, 8 AM to 1 PM",
    "May through October",
], size=(900, 360), ink=(255, 255, 255), paper=(40, 96, 56))
card("insurance_card.png", [
    "Lakeshore Mutual",
    "Member: Sam Rivera",
    "Member ID: LM-204-88-317",
    "Group: 55021",
    "Plan: Silver 2000",
], size=(900, 440))
card("library_card.png", [
    "Dayton Metro Library",
    "Sam Rivera",
    "Card number: D-0098-7654",
    "Expires 08/2029",
], size=(900, 400))
page("bank_letter.png", "Lakeshore Community Bank", [
    ("", "Dear Sam Rivera,"),
    ("", "Your account ending in 4471 was charged a $35.00"),
    ("", "overdraft fee on December 2, 2026."),
    ("", "Your balance on that day was -$12.40."),
    ("", "Account number: 000-318-4471"),
    ("", "Questions? Call (937) 555-0119."),
], size=(1000, 560), bar=(60, 60, 70))
print("pictures written to", OUT)
