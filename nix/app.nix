{
  lib,
  writeShellApplication,
  aikya,
}:
let
  wrapper = writeShellApplication {
    name = "aikya-app";
    text = ''
      # Package-only entry point: never install or mutate user dotfiles.
      if [ "$#" -eq 0 ]; then
        exec ${lib.getExe aikya} --help
      fi
      exec ${lib.getExe aikya} "$@"
    '';
  };
in
{
  type = "app";
  program = "${wrapper}/bin/aikya-app";
  meta = {
    description = "Run aikya CLI without mutating existing user configuration";
  };
}
