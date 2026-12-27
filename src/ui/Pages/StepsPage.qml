import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Components 1.0

StackView {
    id: stepStack

    signal finished
    signal goTemplates

    readonly property var steps: [
        {
            title: "Hi! It`s Umbrage!",
            text: "Before we begin, would you like to use a user repository to retrieve the templates, or would you prefer to specify your own files?",
            image: stepStack.isWinter() ? "qrc:/assets/umbrage-winter-icon2.svg" : "qrc:/assets/umbrage-icon2.svg",
            buttons: [
                {
                    text: "Use Templates",
                    outline: false,
                    onClicked: function () {
                        stepStack.goTemplates();
                    }
                },
                {
                    text: "Choose Manually",
                    outline: true,
                    onClicked: function (page) {
                        page.goNext();
                    }
                }
            ]
        },
        {
            title: "Download Agent",
            text: "Select the DA file to be used during interactions with the device.",
            image: "qrc:/assets/da_icon.svg",
            acceptsFile: true,
            dropTitle: "Drop Download Agent file",
            buttons: [
                {
                    text: "Choose file",
                    outline: false,
                    onClicked: function (page) {
                        page.chooseFile();
                    }
                }
            ]
        },
        {
            title: "Auth File",
            text: "Select the auth file if DAA is enabled in device.",
            image: "qrc:/assets/auth_icon.svg",
            acceptsFile: true,
            dropTitle: "Drop Auth file",
            buttons: [
                {
                    text: "Choose file",
                    outline: false,
                    onClicked: function (page) {
                        page.chooseFile();
                    }
                },
                {
                    text: "Skip",
                    outline: true,
                    onClicked: function (page) {
                        page.skip();
                    }
                }
            ]
        },
        {
            title: "Preloader File",
            text: "Do you have a preloader dump from your device?\nIt can be used for certain exploits.",
            image: "qrc:/assets/preloader_icon.svg",
            acceptsFile: true,
            dropTitle: "Drop Preloader file",
            buttons: [
                {
                    text: "Choose file",
                    outline: false,
                    onClicked: function (page) {
                        page.chooseFile();
                    }
                },
                {
                    text: "Skip",
                    outline: true,
                    onClicked: function (page) {
                        page.skip();
                    }
                }
            ]
        },
    ]

    Component {
        id: stepComponent
        StepComponent {}
    }

    Component.onCompleted: pushStep(0)

    function isWinter() {
        var month = new Date().getMonth();
        return month === 11 || month === 0 || month === 1;
    }

    function pushStep(step) {
        var stepData = stepStack.steps[step];
        var page = stepComponent.createObject(stepStack, {
            step: step,
            stepTitle: stepData.title,
            stepText: stepData.text,
            stepImage: stepData.image,
            acceptsFile: Boolean(stepData.acceptsFile),
            dropTitle: stepData.dropTitle || "",
            isLastStep: step === stepStack.steps.length - 1
        });

        page.buttons = stepData.buttons;
        page.nextRequested.connect(function (nextStep) {
            stepStack.pushStep(nextStep);
        });
        page.backRequested.connect(stepStack.pop);
        page.finishedRequested.connect(function () {
            stepStack.finished();
        });

        push(page);
    }

    function goToStep(step) {
        if (currentItem && currentItem.step === step)
            return;

        var existing = find(function (item) {
            return item.step === step;
        });
        if (existing) {
            pop(existing);
        } else {
            pushStep(step);
        }
    }
}
