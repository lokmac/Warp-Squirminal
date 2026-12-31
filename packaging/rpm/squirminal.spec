%global debug_package %{nil}

Name:           squirminal
Version:        %{?pkg_version}%{!?pkg_version:0.1.0}
Release:        %{?pkg_release}%{!?pkg_release:1}%{?dist}
Summary:        Warp Squirminal — local-AI terminal in the spirit of Warp
License:        AGPL-3.0-only
URL:            https://github.com/lokmac/Warp-Squirminal
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  make
BuildRequires:  cmake
BuildRequires:  pkg-config
BuildRequires:  perl

%description
Warp Squirminal is an open-source terminal that routes all AI features to a
user-configured OpenAI-compatible endpoint (Ollama, vLLM, llama.cpp,
LM Studio, LiteLLM and similar routers). No account, no telemetry, no vendor
cloud. Ships squirminal (GUI entrypoint) and squirminal-tui (full-page terminal UI
with shell, ! command, and / agent modes).

%prep
%autosetup -n %{name}-%{version}

%build
cargo build --release

%install
install -Dm755 target/release/squirminal %{buildroot}%{_bindir}/squirminal
install -Dm755 target/release/squirminal-tui %{buildroot}%{_bindir}/squirminal-tui

%files
%{_bindir}/squirminal
%{_bindir}/squirminal-tui
%license LICENSE LICENSE-MIT NOTICE
%doc README.md CHANGELOG.md docs
