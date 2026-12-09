# Ansible

A self-contained Ansible role that installs stow and runs it in the background on Linux and macOS. It picks the right setup for each machine, so one playbook covers both:

- On **Linux** it creates the systemd user service from [`linux`](../linux/).
- On **macOS** it creates the LaunchAgent from [`macos`](../macos/).

This is the same result as following those two folders by hand, written as a role you can run on one machine or many. The differences are that the role also installs the binary, and it fills in your home directory itself, so there's no `__HOME__` placeholder to replace.

```
ansible/
├── ansible.cfg
├── inventory-local/inventory      runs against this machine
├── main.yml                       the playbook
└── roles/stow/                    the role, with its own README
```

## Run it

You need `ansible-core` 2.16 or later. The role uses only built-in modules, so there are no collections to install. Run these from this directory:

```sh
ansible-playbook main.yml
```

You can also copy the role into your own playbook to modify as desired. 

[The role's README](roles/stow/README.md) lists every variable, explains what the role does on each system, and shows how to use it from your own playbook.

## Check your changes

If you edit the role, lint it the same way the [reference playbooks](https://github.com/karldreher/ansible-playbooks) do:

```sh
uvx ansible-lint
```
