{
  description = "AIKYA — Portable terminal-first developer & SRE workspace, CLI, Home Manager, NVF & NixOS flake";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nvf = {
      url = "github:notashelf/nvf";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    base46-src = {
      url = "github:AvengeMedia/base46/b3beb806e1a5de9ea883b9968274dd908a50ce94";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      home-manager,
      nvf,
      base46-src,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      nvfHelpers = import ./nix/nvf/default.nix { lib = nixpkgs.lib; };

      mkCorePackage =
        pkgs:
        pkgs.callPackage ./nix/package.nix {
          src = self;
        };

      hmModule = import ./nix/hm/default.nix {
        inherit nvf;
        base46Src = base46-src;
        flakeSrc = self;
      };

      nixosModule = import ./nix/nixos/default.nix {
        inherit hmModule;
      };
    in
    {
      lib = {
        inherit (nvfHelpers) mkNeovim;
      };

      overlays.default = final: _prev: {
        aikya = mkCorePackage final;
      };

      homeManagerModules.default = hmModule;
      homeModules.default = hmModule;
      nixosModules.default = nixosModule;
      nvfModules.default = {
        imports = [ nvfHelpers.nvfModule ];
        aikya.base46Src = nixpkgs.lib.mkDefault base46-src;
      };

      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          core = mkCorePackage pkgs;
          nvfNeovim = (nvfHelpers.mkNeovim {
            inherit pkgs nvf;
            base46Src = base46-src;
            src = self;
          }).neovim;
        in
        {
          inherit core;
          nvf-neovim = nvfNeovim;
          default = core;
        }
      );

      apps = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = import ./nix/app.nix {
            inherit (pkgs) lib writeShellApplication;
            aikya = self.packages.${system}.core;
          };
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.callPackage ./nix/devshell.nix { };
        }
      );

      templates.default = {
        path = ./nix/templates/default;
        description = "Host-agnostic AIKYA starter flake for Home Manager and NixOS";
      };

      checks = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          corePkg = self.packages.${system}.core;
          nvfNeovim = self.packages.${system}.nvf-neovim;
          appDefault = self.apps.${system}.default;
        in
        import ./nix/checks/default.nix {
          inherit
            pkgs
            system
            corePkg
            nvfNeovim
            appDefault
            hmModule
            nixosModule
            home-manager
            ;
          inherit (nixpkgs.lib) nixosSystem;
          inherit (pkgs) lib;
          src = self;
        }
      );
    };
}
