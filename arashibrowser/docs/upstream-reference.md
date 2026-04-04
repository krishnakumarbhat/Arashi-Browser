# Upstream Reference Archive

This file preserves the product and architecture references used to shape Arashi after the surrounding Brave, BrowserOS, and Servo folders are removed from the repository.

## Brave references retained

- Brave's public documentation made clear that the public browser repo is mostly for issues, releases, and wiki material rather than the implementation itself.
- Brave Core documentation described Brave as Chromium customization plus build tools, patches, and privacy-oriented integrations such as `adblock-rust`.
- The Arashi takeaways from Brave are product-level, not code-level: privacy-first defaults, removal of wallet and rewards surface, reduced background noise, and a browser identity anchored in user protection rather than monetized extras.

## BrowserOS references retained

- BrowserOS public documentation described a Chromium fork with native AI agents, side-panel chat, provider selection, local-model support, workflows, memory, scheduled tasks, and MCP tooling.
- The Arashi takeaways from BrowserOS are UI and workflow oriented: a right-side assistant deck, explicit provider selection, local-first messaging, quick actions, and a browser experience that treats an assistant as part of the main workspace instead of a separate app.
- BrowserOS also framed the product vocabulary that Arashi keeps: agent mode, workflow-oriented browsing, and strong emphasis on local control.

## Servo references retained

- Servo shaped the runtime direction, but Arashi currently uses Servo only as an external binary handoff instead of embedding a Servo checkout in this repository.
- The practical takeaway is that Arashi keeps a runtime selector and a Servo launch path without depending on a sibling Servo source tree.

## What Arashi keeps

- Brave-inspired direction: privacy posture, crypto-free product policy, and a browser shell that prioritizes user control.
- BrowserOS-inspired direction: assistant-driven browsing, side-panel workflow, provider awareness, and a browser that feels like a work surface.
- Rust-first implementation: Arashi does not reuse Chromium code here. It is a standalone Rust workspace that captures those ideas in a buildable desktop app.

## Key source locations examined

- Brave public product and architecture documentation
- BrowserOS public product documentation and side-panel patterns
- Earlier BrowserOS agent onboarding and side-panel exploration notes
- Servo runtime direction as an external browser-process handoff

## Guidance for future Arashi work

- Preserve the privacy stance even when adding richer browsing features.
- Keep the assistant visibly integrated into the browser surface.
- Prefer local-first defaults and explicit user control over hidden cloud behavior.
- Keep Brave, BrowserOS, and Servo as inspiration and runtime direction, not as a source of copied implementation.