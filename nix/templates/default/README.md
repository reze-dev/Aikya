# AIKYA Starter Flake Template

Initialize a new host configuration from this template:

```sh
nix flake init -t <aikya-flake-url>#default
```

Update the `aikya` input URL to point to your local checkout or fork.
Replace `engineer` with your local system username.
Configure optional consumer assets, such as `programs.aikya.editor.dashboard.panelAsset`, in your private configuration.
