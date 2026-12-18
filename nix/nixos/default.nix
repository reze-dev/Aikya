{
  hmModule,
}:
{ config, lib, options, ... }:
let
  cfg = config.programs.aikya;
  hasUsers = cfg.users != { };
  hasHomeManager = options ? home-manager && options.home-manager ? users;
in
{
  options.programs.aikya = {
    users = lib.mkOption {
      type = lib.types.attrsOf (lib.types.attrsOf lib.types.anything);
      default = { };
      example = lib.literalExpression ''
        {
          engineer = {
            enable = true;
            profile = "dev";
          };
        }
      '';
      description = ''
        Per-user AIKYA Home Manager settings forwarded strictly to
        `home-manager.users.<name>.programs.aikya`. Requires
        `home-manager.nixosModules.home-manager` to be imported.
      '';
    };
  };

  config = lib.mkIf hasUsers (
    lib.mkMerge [
      {
        assertions = [
          {
            assertion = hasHomeManager;
            message = ''
              programs.aikya.users is non-empty, but Home Manager's NixOS module is not imported.
              Add `home-manager.nixosModules.home-manager` alongside `aikya.nixosModules.default`.
            '';
          }
        ];
      }
      (lib.optionalAttrs hasHomeManager {
        home-manager.sharedModules = [ hmModule ];
        home-manager.users = lib.mapAttrs (_user: userAikyaCfg: {
          programs.aikya = userAikyaCfg;
        }) cfg.users;
      })
    ]
  );
}
