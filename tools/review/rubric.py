"""GUI fit v4. All ratings are whole percentages of the current player's needs."""
from statistics import mean

CRITERIA = ("Visual design", "Ease of use", "Navigation", "Feedback", "Customization",
            "Efficiency", "Precision", "Recovery", "Readability")
VISUAL = ("Composition", "Type and spacing", "Imagery and icons", "Visual identity", "State polish")


def compose(visual, ratings):
    if (not isinstance(visual, (tuple, list)) or len(visual) != len(VISUAL)
            or any(type(v) is not int or not 0 <= v <= 100 for v in visual)):
        raise ValueError("Supply five visual craft percentages")
    if not isinstance(ratings, (list, tuple)) or len(ratings) != len(CRITERIA) - 1:
        raise ValueError("Supply eight nonvisual ratings")
    return [(sum(visual) + 2) // 5, *ratings]


WEIGHTS = {
    "basic":    [16, 23, 13, 12,  9,  6,  2, 10, 9],
    "advanced": [12,  9, 10, 12, 19, 13,  8,  9, 8],
    "expert":   [ 8,  4,  7, 13, 21, 16, 16,  9, 6],
}
# Independent design estimates across typical menus, not observations or user research.
# The requested historical clients have equal weight. No inputs to score().
ESTIMATES = {
    "basic": {
        "Badlion": [80, 85, 82, 80, 96, 85, 94, 76, 82],
        "Lunar":   [92, 94, 91, 87, 99, 92, 96, 81, 89],
        "Feather": [86, 88, 85, 81, 96, 87, 95, 77, 84],
    },
    "advanced": {
        "Badlion": [78, 92, 80, 78, 77, 77, 70, 73, 82],
        "Lunar":   [88, 97, 87, 86, 82, 85, 76, 80, 87],
        "Feather": [84, 94, 82, 79, 80, 80, 73, 74, 83],
    },
    "expert": {
        "Badlion": [76, 97, 79, 74, 55, 61, 50, 66, 81],
        "Lunar":   [86, 99, 85, 82, 58, 68, 56, 74, 86],
        "Feather": [82, 98, 80, 75, 61, 63, 53, 67, 82],
    },
}


def score(role, ratings):
    if (not isinstance(ratings, (tuple, list)) or len(ratings) != len(CRITERIA)
            or any(type(x) is not int or not 0 <= x <= 100 for x in ratings)):
        raise ValueError("Supply one integer from 0 to 100 for each criterion")
    weights = WEIGHTS[role]
    if sum(weights) != 100 or len(weights) != len(CRITERIA):
        raise ValueError("Invalid weighting")
    return sum(x * w for x, w in zip(ratings, weights)) / 1000


def public():
    refs = {}
    for role, clients in ESTIMATES.items():
        refs[role] = dict(values=[round(mean(col), 1) for col in zip(*clients.values())],
                          total=round(mean(score(role, r) for r in clients.values()), 3))
    return dict(version=4, criteria=CRITERIA, visual=VISUAL, weights=WEIGHTS, competitor=refs,
                estimates=ESTIMATES)
