# Security

## Reporting a security fault

Please do not report a security fault in a public GitHub issue. A public issue tells everyone about the fault before there is a fix.

Report it privately instead, in one of two ways:

1. **On GitHub.** Open the [private report form](https://github.com/MSkill1/zynkbot/security/advisories/new). It is the "Report a vulnerability" button under this repository's Security tab. What you send there is seen only by the maintainer.
2. **By email.** Write to **matt@containai.ai**.

It helps to say:

- which Zynkbot version you have (the About window shows it), and on which device and system;
- what you did, step by step, and what happened;
- what someone could do with the fault, as far as you can tell.

## What happens next

- You get an answer within 72 hours.
- A confirmed fault is put ahead of other work, and the fix goes out in a new release.
- The release notes say what was fixed and thank you by name, unless you would rather not be named.

Please keep the fault to yourself until the fixed release is out. There is no paid reward for reports.

## Versions that get fixes

Fixes go into the newest release and the newest beta. Older versions are not patched: update to get the fix.

## What the privacy claims rest on

- **Memories and keys stay on the device.** Memories, conversations and API keys are kept in files on your own device. Zynkbot needs no account.
- **Sync is direct.** ZynkSync, ZynkLink and ZChat connect paired devices to each other over mutual TLS with pinned certificates. There is no relay server in between.
- **What leaves the device depends first on the model you choose.** A cloud model receives your messages and the memories recalled for them. A model that runs on the device sends them to no one.

The full list of what stays on the device and what leaves it, and when, is in [the architecture document](docs/architecture_and_development/ARCHITECTURE_COMPREHENSIVE.md#security--privacy).

The code is public so that these statements can be checked. Zynkbot has not yet been audited by an outside firm.
