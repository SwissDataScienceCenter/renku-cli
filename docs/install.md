# Install

The binary name for the renku-cli is `rnk`.

## Manual

You can download the binary for your platform from the [release
page](https://github.com/SwissDataScienceCenter/renku-cli/releases/latest).

If you run on MacOS, download the `*-darwin` binary. If you run some
form of linux, try `*-amd64` or `*-aarch64`. Last for Windows use the
`*-windows` binary.

Once downloaded, you can simply execute it without any further
installation step.

## Nix and NixOS

### Nix

If you are a [nix](https://nixos.org/nix) user and have flakes
enabled, you can install rnk from this repository:

```
nix profile install github:SwissDatascienceCenter/renku-cli/<version>
```

If `/<version>` is omitted, it will install the current development
version right off the `main` branch.

If you want to try it out without installing:
```
nix run github:SwissDatascienceCenter/renku-cli
```

When installing the package via `install` or including it into your
NixOS configuration, the shell completions are already installed.

### NixOS

When you are a NixOS user, you can include the flake and select the
provided package in your `configuration.nix`. Here is an example:

``` nix
{
  description = "Example rnk for NixOS";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-24.05";
    rnk.url = "github:SwissDataScienceCenter/renku-cli/<version>";
  };

  outputs = inputs @ {
    self,
    nixpkgs,
    rnk,
    ...
  }: let
    system = "x86_64-linux";

    overlays = [
      # ... more of your overlays
      rnk.overlays.default
    ];

    pkgsBySystem = system:
      import nixpkgs {
        inherit system;
        inherit overlays;
      };

    modules = [
      {
        # build as a container to remove the need for specific
        # filesystems
        boot.isContainer = true;
        system.stateVersion = "24.05";
        # set pkgs to be the one with overlays applied
        nixpkgs.pkgs = pkgsBySystem system;
      }

      # select rnk as a package in your modules
      ({pkgs, ...}: {environment.systemPackages = [pkgs.rnk];})
    ];
  in {
    nixosConfigurations.mymachine = nixpkgs.lib.nixosSystem {
      inherit system modules;
      specialArgs = inputs;
    };
  };
}
```

The above configuration can be build into a NixOS system:
``` bash
nix build .#nixosConfigurations.mymachine.config.system.build.toplevel
```

If you are not using flakes, you can import the derivation from
`default.nix`.

You can omit `/<version>` in the input url, if you want to install
latest development version, otherwise replace `<version>` with an
existing tag.

## Linux and Mac User

The convenient way is to use the `install.sh` script that is
provided from this repository. It will download the correct binary
from the release page and put it in `/usr/local/bin` on your system,
using `sudo` if that directory is not writable. If `sudo` is not
available, it installs into `~/.local/bin` instead. It only requires
`curl` and `tar`.

```
curl -sfSL https://raw.githubusercontent.com/SwissDataScienceCenter/renku-cli/main/install.sh | bash
```

Options can be passed through bash with `-s --`, for example to
install a specific version into a custom directory:

```
curl -sfSL https://raw.githubusercontent.com/SwissDataScienceCenter/renku-cli/main/install.sh | bash -s -- -t v0.8.0 -d ~/bin
```

The install directory can also be set with the `RNK_INSTALL_DIR`
environment variable. Run the script with `-h` to see all options.

If you want to uninstall, simply remove the `rnk` file from the
directory it was installed into.


## Shell Completion

For convenience, the cli tool can generate completion commands for
several shells. You can use it for inclusion in your `.bashrc` or
similar setups.

These have to be "sourced" into into your current shell:

```bash
# Bash
echo "source <(COMPLETE=bash rnk)" >> ~/.bashrc

# Fish
echo "COMPLETE=fish rnk | source" >> ~/.config/fish/config.fish

# Zsh
echo "source <(COMPLETE=zsh rnk)" >> ~/.zshrc

# Powershell
echo '$env:COMPLETE = "powershell"; rnk | Out-String | Invoke-Expression; Remove-Item Env:\COMPLETE' >> $PROFILE
```


Add this line to your `.bashrc` to have these completions available
when you enter bash.

With this enabled, when you type `rnk <tab>` you will be presented
with possible options, that are narrowed down the more letters you
type.

Many completions (e.g. session launcher or resource class ids) come
with a short description. Zsh and fish show these descriptions next
to each option. Bash has no native support for descriptions, so the
standard bash completion only shows the values.

As an alternative, there is a bash completion that shows the
descriptions whenever bash lists the options (e.g. when pressing
`<tab>` twice). The inserted text is always just the value. Use it
instead of the standard bash completion above:

```bash
echo "source <(COMPLETE=bash-desc rnk)" >> ~/.bashrc
```

> **Note:** the `bash-desc` completion is experimental and may be
> removed in the future.

This completion also shows the descriptions when using
[fzf-tab-completion](https://github.com/lincheney/fzf-tab-completion)
for bash, and lets you search them in fzf.

### Fuzzy completion with fzf

Picking ids from a long list is much easier with a fuzzy finder.
If you have [fzf](https://github.com/junegunn/fzf) installed, the
following plugins replace the default tab completion menu with fzf,
including the descriptions of each option:

- Zsh: [fzf-tab](https://github.com/Aloxaf/fzf-tab) (recommended,
  gives the best experience)
- Bash: [fzf-tab-completion](https://github.com/lincheney/fzf-tab-completion),
  together with `COMPLETE=bash-desc` as described above
  (experimental, may be removed in the future)
