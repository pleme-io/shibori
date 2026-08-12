{
  description = "Shibori (絞り) — optimal-alignment fuzzy scoring with a typed contract: smart-case vs insensitive, whitespace-split vs whole-needle";

  inputs.substrate.url = "github:pleme-io/substrate";

  outputs =
    { substrate, ... }:
    substrate.rust.library {
      src = ./.;
    };
}
