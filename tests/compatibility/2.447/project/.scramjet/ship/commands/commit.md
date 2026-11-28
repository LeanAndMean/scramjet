---
description: Commit the changes with a message in the project's style
argument-hint: "[what the change is for]"
---
# Commit the changes

## Goals

- The changes are committed, with a message in the style of the project's recent commits.

## What it is for

<user-context>
$ARGUMENTS
</user-context>

## Commit

If the changes were not reviewed earlier in this conversation, delegate `ship:review`
first. Get the instructions of `/ship:message` for the message, then show the user
the message and the files it covers, and commit once they agree.
