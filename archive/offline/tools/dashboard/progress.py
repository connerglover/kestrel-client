"""Check Java 1.8.9 gameplay milestones and record sent chat updates."""
import argparse

if __package__:
    from . import refresh
else:
    import refresh


def report(state, notified=None):
    directory = refresh.OUT / 'chat-milestones-1.8.9'
    reached = state['crossed']
    if notified is not None:
        if notified not in reached:
            raise ValueError('Only a reached milestone can be recorded')
        if directory.resolve() != directory:
            raise ValueError('Redirected chat record directory')
        directory.mkdir(parents=True, exist_ok=True)
        (directory / f'{notified:.1f}.sent').touch(exist_ok=False)
    pending = [p for p in reached if not (directory / f'{p:.1f}.sent').is_file()]
    print(f"Java 1.8.9 gameplay verified {state['verified']}/{state['total']} ({state['percent']:g}%)")
    if pending:
        print('Chat update due for', ', '.join(f'{p:g}%' for p in pending))
    if state['next'] is not None:
        print(f"Next update at {state['next']:g}%")
    return pending


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--notified', type=int, help='Record one milestone after sending its chat update')
    args = parser.parse_args()
    report(refresh.progress_alerts(refresh.ledger()), args.notified)
