
# prevent library files from being installed
%global cargo_install_lib 0

# disable debuginfo package generation (debugsourcefiles.list is empty for Rust)
%global debug_package %{nil}

Name:            pwsp-git
Version:         {{{ git describe --tags --always | sed 's/^v//' | sed -E 's/-([0-9]+)-(g[0-9a-f]+)/^git.\1.\2/' }}}
Release:         1%{?dist}
Summary:         Lets you play audio files through your microphone (git version)

License:         MIT

URL:             https://github.com/arabianq/pipewire-soundpad
VCS:             {{{ git_dir_vcs }}}
Source:          {{{ git_cwd_pack }}}


BuildRequires: rust
BuildRequires: cargo
BuildRequires: pipewire-devel
%if 0%{?suse_version}
BuildRequires: alsa-devel
BuildRequires: dbus-1-devel
BuildRequires: libopenssl-devel
%else
BuildRequires: alsa-lib-devel
BuildRequires: dbus-devel
BuildRequires: openssl-devel
%endif
BuildRequires: clang-devel
BuildRequires: cmake
BuildRequires: pkgconfig
%if 0%{?suse_version} && 0%{?suse_version} <= 1500
BuildRequires: gcc13-c++
%endif



# Declare compatibility and conflicts with the stable package
Provides:        pwsp = %{version}-%{release}
Conflicts:       pwsp

%global _description %{expand:
PWSP lets you play audio files through your microphone. Has both CLI and
GUI clients. This is the latest development (git) version.}

%description %{_description}

%prep
{{{ git_cwd_setup_macro }}}


%build
%if 0%{?suse_version} && 0%{?suse_version} <= 1500
export CC=gcc-13
export CXX=g++-13
%endif
cargo build --release --locked


%install
install -Dm755 target/release/pwsp-cli %{buildroot}%{_bindir}/pwsp-cli
install -Dm755 target/release/pwsp-daemon %{buildroot}%{_bindir}/pwsp-daemon
install -Dm755 target/release/pwsp-gui %{buildroot}%{_bindir}/pwsp-gui

install -Dm644 pwsp-gui/assets/ru.arabianq.pwsp.desktop %{buildroot}%{_datadir}/applications/ru.arabianq.pwsp.desktop
install -d %{buildroot}%{_datadir}/icons
cp -R pwsp-gui/assets/hicolor %{buildroot}%{_datadir}/icons/

install -Dm644 pwsp-daemon/assets/pwsp-daemon.service %{buildroot}/usr/lib/systemd/user/pwsp-daemon.service

%post
%systemd_user_post pwsp-daemon.service

%preun
%systemd_user_preun pwsp-daemon.service

%postun
%systemd_user_postun_with_restart pwsp-daemon.service

%files
%license LICENSE
%doc README.md
%{_bindir}/pwsp-cli
%{_bindir}/pwsp-daemon
%{_bindir}/pwsp-gui
%{_datadir}/applications/ru.arabianq.pwsp.desktop
%{_datadir}/icons/hicolor/*/apps/ru.arabianq.pwsp.png
%{_datadir}/icons/hicolor/scalable/apps/ru.arabianq.pwsp.svg
/usr/lib/systemd/user/pwsp-daemon.service

%changelog
{{{ git_dir_changelog }}}

