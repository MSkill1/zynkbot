# Kit store

The purchase path for paid kits. Stripe takes the payment on the website, a
small Cloudflare Worker (free tier) mints a code per purchase and checks codes
when the app redeems them. Nothing personal is stored: no email, no name, no
code in any log.

Files: `worker.js` (the worker), `wrangler.toml` (its config). The website
pages are in the containai_site repo under `zynkbot/kits/` and
`zynkbot/kits/thanks/`.

## Setup, step by step

1. **Stripe account.** Create a Stripe account for containai.ai.

2. **Product.** Products, "Add product": name `Zynkbot Kitchen kit`, a
   one-time price.

3. **Payment Link.** Payment Links, "New", pick the product. Under
   "After payment" choose "Don't show confirmation page" and set the redirect
   to

       https://containai.ai/zynkbot/kits/thanks/?session_id={CHECKOUT_SESSION_ID}

   Under "Metadata" add `kit` = `kitchen`. Save, copy the link URL.

4. **KV namespace.** In this folder:

       npm i -g wrangler
       wrangler login
       wrangler kv namespace create CODES

   Paste the printed id into `wrangler.toml` where it says
   `PASTE_KV_NAMESPACE_ID_HERE`.

5. **Deploy.**

       wrangler deploy

6. **Domain.** containai.ai has to be a zone in the Cloudflare account for the
   `kits.containai.ai` route in `wrangler.toml` to work; Cloudflare then adds
   the DNS record itself on deploy. If the domain is not on Cloudflare yet,
   add it there first (or use the `*.workers.dev` address that `wrangler
   deploy` prints and change the address in the thanks page and the app).

7. **Webhook.** Stripe, Developers, Webhooks, "Add endpoint":
   URL `https://kits.containai.ai/webhook`, event
   `checkout.session.completed` (also check
   `checkout.session.async_payment_succeeded` for the odd delayed payment
   method). Reveal the signing secret and give it to the worker:

       wrangler secret put STRIPE_WEBHOOK_SECRET

   Paste the secret at the prompt. It lives only in Cloudflare.

8. **Buy page.** In `containai_site/zynkbot/kits/index.html` replace
   `STRIPE_PAYMENT_LINK_HERE` with the Payment Link URL from step 3.

9. **Try it.** Stripe's test mode works end to end: a test Payment Link, a
   test webhook endpoint (its own secret) and card 4242 4242 4242 4242. The
   thanks page should show a code within a few seconds.

## Lost code

The customer has the receipt email from Stripe, with the date and amount.

1. Stripe dashboard, Payments, find the payment, open it. The checkout
   session id (`cs_...`) is on the payment page (or under "Events and logs").
2. In this folder:

       wrangler kv key get --binding CODES --remote "session:cs_..."

   That prints the code. Send it to them.

To see how many installs a code has used:

    printf 'KITCHEN-XXXX-XXXX-XXXX' | sha256sum
    wrangler kv key get --binding CODES --remote "code:<that hash>"

## What the worker stores

- `code:<sha256 hex of the canonical code>` → `{"kit":"kitchen","session":"cs_...","issued":"<iso>","redeemed":0,"max":5}`
- `session:<checkout session id>` → the code

The code format is `KITCHEN-XXXX-XXXX-XXXX`: twelve letters from
`23456789ABCDEFGHJKMNPQRSTVWXYZ` (no 0, O, 1, I, L or U). The app may send it
in any case, with or without the hyphens, with or without the `KITCHEN-` part.
