{
  description = "Consumer starter configuration for AIKYA on NixOS / Home Manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    aikya = {
      url = "github:example/aikya";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.home-manager.follows = "home-manager";
    };
  };

  outputs =
    {
      nixpkgs,
      home-manager,
      aikya,
      ...
    }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      # Standalone Home Manager starter (host-agnostic; set your local username and home path)
      homeConfigurations."engineer" = home-manager.lib.homeManagerConfiguration {
        inherit pkgs;
        modules = [
          aikya.homeManagerModules.default
          {
            home = {
              username = "engineer";
              homeDirectory = "/var/lib/aikya-engineer";
              stateVersion = "25.11";
            };

            programs.aikya = {
              enable = true;
              profile = "dev";
              workspace.projectRoots = [ "~/Projects" ];
              theme.variant = "dark";
              editor.appName = "aikya-nvim";
            };
          }
        ];
      };

      # NixOS system bridge starter delegating user workspace state to Home Manager
      nixosConfigurations."workstation" = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [
          home-manager.nixosModules.home-manager
          aikya.nixosModules.default
          {
            system.stateVersion = "25.11";
            home-manager = {
              useGlobalPkgs = true;
              useUserPackages = true;
            };
            users.users.engineer.isNormalUser = true;

            programs.aikya.users.engineer = {
              enable = true;
              profile = "full";
              workspace.projectRoots = [ "~/Projects" ];
            };
          }
        ];
      };
    };
}
