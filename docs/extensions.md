# Extension manifests

Install a JSON file from **Extensions**. New extensions start disabled with composer access off. Enable the extension and grant composer access to register its actions in **Commands**. An action fills the draft for the current conversation. Review or edit the draft before sending it.

```json
{
  "format": 1,
  "name": "Rust review",
  "description": "Prepares a Rust review request.",
  "actions": [
    {
      "label": "Review lifetimes",
      "draft": "Review the supplied Rust files for ownership and lifetime issues."
    }
  ]
}
```

The manifest supports up to 20 actions. Open an installed extension to edit action drafts, revoke access, disable it or remove it.
