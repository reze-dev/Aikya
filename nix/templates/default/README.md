# AIKYA Starter Flake Template

Initialize a new host configuration from this template:

```sh
nix flake init -t <aikya-flake-url>#default
```

Update the `aikya` input URL to your local checkout or fork, replace `engineer`
with your local system user, and configure optional consumer assets (such as
`programs.aikya.editor.dashboard.panelAsset`) directly in your private config.
